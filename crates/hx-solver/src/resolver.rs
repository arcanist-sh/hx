//! Dependency resolver using backtracking search.
//!
//! This implements a modular constraint satisfaction solver that resolves
//! package dependencies by exploring version choices and backtracking
//! when conflicts are found. A plan it returns meets every requirement it
//! came across: each selected version is one that all the packages selected
//! with it allow.

use crate::package::{Dependency, InstallPlan, Package, PackageIndex, ResolvedPackage};
use crate::version::{Version, VersionConstraint};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use tracing::{debug, trace};

/// Error type for resolution failures.
#[derive(Debug, Clone, thiserror::Error)]
pub enum ResolveError {
    #[error(
        "package not found: {name}\n\n  The package '{name}' was not found in the Hackage index.\n\n  Suggestions:\n    - Check the spelling of the package name\n    - Run `cabal update` to refresh the package index\n    - Verify the package exists on Hackage: https://hackage.haskell.org/package/{name}"
    )]
    PackageNotFound { name: String },

    #[error("no version of {package} satisfies {constraint}\n\n  Available versions: {}\n\n  Suggestions:\n    - Relax the version constraint in your .cabal file\n    - Check if a newer version exists that satisfies other constraints", .available.join(", "))]
    NoMatchingVersion {
        package: String,
        constraint: VersionConstraint,
        available: Vec<String>,
    },

    #[error("version conflict for {package}\n\n  Required: {required}\n  But already selected: {selected}\n  Required by: {}\n\n  Suggestions:\n    - Check for conflicting version bounds in your dependencies\n    - Try allowing a wider version range", .required_by.join(", "))]
    VersionConflict {
        package: String,
        required: VersionConstraint,
        selected: Version,
        required_by: Vec<String>,
    },

    #[error("dependency cycle detected\n\n  Cycle: {}\n\n  This usually indicates a problem with package metadata on Hackage.", .0.join(" -> "))]
    CycleDetected(Vec<String>),

    #[error(
        "resolution exhausted after {attempts} attempts\n\n  The solver tried {attempts} combinations without finding a valid solution.\n\n  Suggestions:\n    - Simplify your dependencies\n    - Try pinning specific versions\n    - Check for known incompatibilities between packages"
    )]
    Exhausted { attempts: usize },
}

/// Packages that ship with GHC and cannot be reinstalled from Hackage — the
/// runtime system and the wired-in / compiler-internal libraries. cabal never
/// solves these from Hackage; their versions are fixed by the toolchain.
///
/// The resolver treats a dependency on them as toolchain-provided: if a version
/// was seeded into `ResolverConfig.installed` (from `ghc-pkg`), the constraint
/// is checked against it; otherwise the requirement is skipped rather than
/// failing with "package not found" (e.g. `rts` has no Hackage entry) or
/// chasing false cycles through them (e.g. `ghc-prim -> deepseq -> ghc-prim`).
///
/// Deliberately excludes reinstallable boot packages (containers, text,
/// bytestring, mtl, transformers, …): those resolve from Hackage so projects
/// can use newer versions than GHC bundles.
pub fn is_ghc_builtin(name: &str) -> bool {
    matches!(
        name,
        "base"
            | "ghc"
            | "ghc-bignum"
            | "ghc-boot"
            | "ghc-boot-th"
            | "ghc-experimental"
            | "ghc-heap"
            | "ghc-internal"
            | "ghc-prim"
            | "ghci"
            | "integer-gmp"
            | "libiserv"
            | "rts"
            | "system-cxx-std-lib"
            | "template-haskell"
    )
}

/// Configuration for the resolver.
#[derive(Debug, Clone)]
pub struct ResolverConfig {
    /// Maximum number of versions to try before giving up
    pub max_attempts: usize,
    /// Prefer newer versions over older ones
    pub prefer_newest: bool,
    /// Packages that are already installed (don't need resolution)
    pub installed: HashMap<String, Version>,
    /// Versions present in the compiler's package database. Selecting one of
    /// these exact versions uses the installed instance, whose dependencies
    /// are installed with it, so the release's Hackage bounds are not
    /// re-checked: GHC 9.14 ships `array-0.5.8.0` built against `base-4.22`,
    /// although every `array` release on Hackage requires `base < 4.22`
    /// (hx#83). cabal uses the installed instance the same way.
    pub installed_instances: HashMap<String, Version>,
}

impl Default for ResolverConfig {
    fn default() -> Self {
        Self {
            max_attempts: 100_000,
            prefer_newest: true,
            installed: HashMap::new(),
            installed_instances: HashMap::new(),
        }
    }
}

/// The dependency resolver.
pub struct Resolver<'a> {
    /// Package index with available versions
    index: &'a PackageIndex,
    /// Resolver configuration
    config: ResolverConfig,
}

impl<'a> Resolver<'a> {
    /// Create a new resolver with the given package index.
    pub fn new(index: &'a PackageIndex) -> Self {
        Self {
            index,
            config: ResolverConfig::default(),
        }
    }

    /// Create a resolver with custom configuration.
    pub fn with_config(index: &'a PackageIndex, config: ResolverConfig) -> Self {
        Self { index, config }
    }

    /// Resolve dependencies for a root package.
    pub fn resolve(
        &self,
        root: &str,
        constraint: &VersionConstraint,
    ) -> Result<InstallPlan, ResolveError> {
        self.resolve_all(&[Dependency::with_constraint(root, constraint.clone())])
    }

    /// Resolve multiple root dependencies.
    pub fn resolve_all(&self, deps: &[Dependency]) -> Result<InstallPlan, ResolveError> {
        let mut search = Search {
            index: self.index,
            config: &self.config,
            // Installed packages are selected from the start.
            selected: self.config.installed.clone(),
            attempts: 0,
        };
        let roots = deps
            .iter()
            .map(|dep| {
                Rc::new(Requirement {
                    package: dep.name.clone(),
                    constraint: dep.constraint.clone(),
                    parent: None,
                })
            })
            .collect();

        search.solve(roots)?;
        Ok(search.to_install_plan())
    }
}

/// A requirement on a package: the versions it may have, and who asks.
#[derive(Debug)]
struct Requirement {
    package: String,
    constraint: VersionConstraint,
    /// The selected package that depends on it; `None` for a root dependency.
    parent: Option<String>,
}

/// Selected versions that cannot go together.
#[derive(Debug)]
struct Conflict {
    /// The packages whose selected versions take part. Another version of a
    /// package that is not among them cannot resolve the conflict.
    packages: BTreeSet<String>,
    /// What to report if no other version of them resolves it.
    error: ResolveError,
}

/// A package that needs a version, and the versions still to try.
struct Choice<'a> {
    /// The requirement that brought the package up.
    req: Rc<Requirement>,
    /// The other requirements on the package that were pending then.
    others: Vec<Rc<Requirement>>,
    package: &'a Package,
    /// The versions that these requirements allow and that are still to
    /// try, the preferred one first.
    candidates: std::vec::IntoIter<&'a Version>,
    /// What was pending when the package came up, `others` included.
    pending: Vec<Rc<Requirement>>,
    /// The packages that the versions tried so far conflicted with.
    conflicting: BTreeSet<String>,
    /// Why the first, preferred version failed.
    first_error: Option<ResolveError>,
}

impl Choice<'_> {
    /// The conflict that remains when no version fits: what the versions
    /// conflicted with and what restricted the choice cannot go together.
    fn exhausted(self) -> Conflict {
        let name = &self.req.package;
        let requirements = || std::iter::once(&self.req).chain(&self.others);

        let mut packages = self.conflicting;
        packages.remove(name);
        packages.extend(requirements().filter_map(|r| r.parent.clone()));

        let error = match self.first_error {
            Some(error) => error,
            // The requirements allowed no version to begin with.
            None => {
                let mut constraints: Vec<&VersionConstraint> = Vec::new();
                for requirement in requirements() {
                    if !constraints.contains(&&requirement.constraint) {
                        constraints.push(&requirement.constraint);
                    }
                }
                let constraint = constraints
                    .into_iter()
                    .cloned()
                    .reduce(VersionConstraint::and)
                    .unwrap_or(VersionConstraint::Any);
                debug!("No matching version for {} {}", name, constraint);
                ResolveError::NoMatchingVersion {
                    package: name.clone(),
                    constraint,
                    available: self
                        .package
                        .versions_descending()
                        .iter()
                        .map(|v| v.to_string())
                        .collect(),
                }
            }
        };
        Conflict { packages, error }
    }
}

/// What meeting the pending requirements comes to.
enum Outcome<'a> {
    /// All of them are met.
    Done,
    /// A package needs a version.
    Choose(Choice<'a>),
    /// One of them does not allow the version selected for its package.
    Conflict(Conflict),
}

/// The next step of the search.
enum Step {
    /// Meet these requirements.
    Meet(Vec<Rc<Requirement>>),
    /// Change a choice that takes part in this conflict.
    Resolve(Conflict),
}

/// A depth-first search for a version of every required package.
struct Search<'a> {
    index: &'a PackageIndex,
    config: &'a ResolverConfig,
    /// The version selected for each package so far.
    selected: HashMap<String, Version>,
    /// Number of versions tried.
    attempts: usize,
}

impl<'a> Search<'a> {
    /// Select versions until `roots` and the dependencies of every selected
    /// version are met.
    ///
    /// Each choice of a version keeps what was pending when it was made, so
    /// when a version fails nothing that was required is lost: the next
    /// version, or an earlier choice, meets the same requirements again.
    /// Dropping the requirement that failed and carrying on with the rest
    /// would return versions that do not go together (`directory-1.3.11.1`,
    /// which needs `filepath >= 1.5`, beside `filepath-1.4.301.0`), and a
    /// build with such a lockfile fails in cabal.
    ///
    /// A conflict names the packages whose versions take part in it. A
    /// choice that is not among them is given up without trying its other
    /// versions, which could not help. When no version of a package is
    /// left, the packages that restricted the choice join the conflict.
    fn solve(&mut self, roots: Vec<Rc<Requirement>>) -> Result<(), ResolveError> {
        // The choices that can still change, the latest last.
        let mut choices: Vec<Choice<'a>> = Vec::new();
        let mut step = Step::Meet(roots);
        loop {
            step = match step {
                Step::Meet(pending) => match self.next_choice(pending)? {
                    Outcome::Done => return Ok(()),
                    Outcome::Choose(choice) => self.try_next_version(choice, &mut choices)?,
                    Outcome::Conflict(conflict) => Step::Resolve(conflict),
                },
                Step::Resolve(conflict) => {
                    let Some(mut choice) = choices.pop() else {
                        // No choice is left that could resolve it.
                        return Err(conflict.error);
                    };
                    self.selected.remove(&choice.req.package);
                    if conflict.packages.contains(&choice.req.package) {
                        debug!("Backtracking: undoing choice for {}", choice.req.package);
                        choice.conflicting.extend(conflict.packages);
                        if choice.first_error.is_none() {
                            choice.first_error = Some(conflict.error);
                        }
                        self.try_next_version(choice, &mut choices)?
                    } else {
                        // This package has no part in the conflict, so no
                        // other version of it resolves it: an earlier choice
                        // has to change.
                        debug!("Backjumping over {}", choice.req.package);
                        Step::Resolve(conflict)
                    }
                }
            };
        }
    }

    /// Take requirements off `pending`, the last first, until one is on a
    /// package that needs a version. The dependencies of a package are so
    /// met before what was pending when it was selected.
    fn next_choice(&self, mut pending: Vec<Rc<Requirement>>) -> Result<Outcome<'a>, ResolveError> {
        let index = self.index;

        let (req, package) = loop {
            let Some(req) = pending.pop() else {
                return Ok(Outcome::Done);
            };
            trace!("Resolving requirement: {} {}", req.package, req.constraint);

            // A selected package is not chosen again, which also ends a
            // dependency cycle.
            if let Some(selected) = self.selected.get(&req.package) {
                if req.constraint.matches(selected) {
                    continue;
                }
                debug!(
                    "Conflict: {} {} doesn't satisfy {}",
                    req.package, selected, req.constraint
                );
                let mut packages = BTreeSet::from([req.package.clone()]);
                packages.extend(req.parent.clone());
                return Ok(Outcome::Conflict(Conflict {
                    packages,
                    error: ResolveError::VersionConflict {
                        package: req.package.clone(),
                        required: req.constraint.clone(),
                        selected: selected.clone(),
                        required_by: vec![
                            req.parent.clone().unwrap_or_else(|| "(root)".to_string()),
                        ],
                    },
                }));
            }

            // GHC-bundled, non-reinstallable packages that weren't seeded with
            // a concrete version: treat as toolchain-provided and skip, rather
            // than failing to find them on Hackage or cycling through them.
            if is_ghc_builtin(&req.package) {
                trace!("Skipping GHC-bundled package: {}", req.package);
                continue;
            }

            match index.get_package(&req.package) {
                Some(package) => break (req, package),
                // A project's own (root) dependency that isn't on Hackage is
                // a real error — most likely a typo.
                None if req.parent.is_none() => {
                    return Err(ResolveError::PackageNotFound {
                        name: req.package.clone(),
                    });
                }
                // Transitive deps can come from `.cabal` conditionals/flags
                // this parser doesn't evaluate — e.g. the `unbuildable`
                // sentinel used in an `else` branch to disable a component.
                // Skip rather than aborting the whole resolution.
                None => debug!(
                    "Skipping unresolvable transitive dependency '{}' (from {:?})",
                    req.package, req.parent
                ),
            }
        };

        // Requirements on this package that are still pending restrict the
        // choice too.
        let others: Vec<Rc<Requirement>> = pending
            .iter()
            .filter(|other| other.package == req.package)
            .cloned()
            .collect();
        let mut candidates: Vec<&'a Version> = package
            .matching_versions(&req.constraint)
            .into_iter()
            .filter(|version| others.iter().all(|other| other.constraint.matches(version)))
            .collect();
        // Newest first, unless the oldest is preferred.
        if !self.config.prefer_newest {
            candidates.reverse();
        }

        Ok(Outcome::Choose(Choice {
            req,
            others,
            package,
            candidates: candidates.into_iter(),
            pending,
            conflicting: BTreeSet::new(),
            first_error: None,
        }))
    }

    /// Select the next version of `choice` and say what is pending then, or
    /// what conflict remains when it has no version left.
    fn try_next_version(
        &mut self,
        mut choice: Choice<'a>,
        choices: &mut Vec<Choice<'a>>,
    ) -> Result<Step, ResolveError> {
        let Some(version) = choice.candidates.next() else {
            return Ok(Step::Resolve(choice.exhausted()));
        };
        self.attempts += 1;
        if self.attempts > self.config.max_attempts {
            return Err(ResolveError::Exhausted {
                attempts: self.attempts,
            });
        }
        let name = &choice.req.package;
        debug!("Selected {} {}", name, version);

        let mut pending = choice.pending.clone();
        if self.config.installed_instances.get(name) == Some(version) {
            debug!(
                "Using the installed instance of {} {}; its dependencies are installed",
                name, version
            );
        } else if let Some(pv) = choice.package.get_version(version) {
            pending.extend(pv.dependencies.iter().map(|dep| {
                Rc::new(Requirement {
                    package: dep.name.clone(),
                    constraint: dep.constraint.clone(),
                    parent: Some(name.clone()),
                })
            }));
        }

        self.selected.insert(name.clone(), version.clone());
        choices.push(choice);
        Ok(Step::Meet(pending))
    }

    /// The selected packages, each after its dependencies.
    fn to_install_plan(&self) -> InstallPlan {
        let mut plan = InstallPlan::new();
        let mut visited = HashSet::new();

        // Build plan in dependency order using DFS
        for (name, version) in &self.selected {
            self.add_to_plan_recursive(name, version, &mut plan, &mut visited);
        }

        plan
    }

    fn add_to_plan_recursive(
        &self,
        name: &str,
        version: &Version,
        plan: &mut InstallPlan,
        visited: &mut HashSet<String>,
    ) {
        if visited.contains(name) {
            return;
        }
        visited.insert(name.to_string());

        // Get dependencies and add them first
        let mut dep_names = Vec::new();
        if let Some(pv) = self.index.get_package_version(name, version) {
            for dep in &pv.dependencies {
                if let Some(dep_version) = self.selected.get(&dep.name) {
                    self.add_to_plan_recursive(&dep.name, dep_version, plan, visited);
                    dep_names.push(dep.name.clone());
                }
            }
        }

        plan.add(ResolvedPackage {
            name: name.to_string(),
            version: version.clone(),
            dependencies: dep_names,
        });
    }
}

impl Default for Version {
    fn default() -> Self {
        Version::new(vec![0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::PackageVersion;

    fn create_test_index() -> PackageIndex {
        let mut index = PackageIndex::new();

        // base package (simulating GHC base)
        let base_4_18 = PackageVersion::new("base", "4.18.0".parse().unwrap());
        index.add_package_version(base_4_18);

        // text package
        let mut text_2_0 = PackageVersion::new("text", "2.0.0".parse().unwrap());
        text_2_0.add_dependency(Dependency::with_constraint(
            "base",
            VersionConstraint::GreaterThanOrEqual("4.16".parse().unwrap()),
        ));
        index.add_package_version(text_2_0);

        let mut text_2_1 = PackageVersion::new("text", "2.1.0".parse().unwrap());
        text_2_1.add_dependency(Dependency::with_constraint(
            "base",
            VersionConstraint::GreaterThanOrEqual("4.17".parse().unwrap()),
        ));
        index.add_package_version(text_2_1);

        // aeson depends on text
        let mut aeson_2_2 = PackageVersion::new("aeson", "2.2.0".parse().unwrap());
        aeson_2_2.add_dependency(Dependency::with_constraint(
            "base",
            VersionConstraint::GreaterThanOrEqual("4.17".parse().unwrap()),
        ));
        aeson_2_2.add_dependency(Dependency::with_constraint(
            "text",
            VersionConstraint::GreaterThanOrEqual("2.0".parse().unwrap()),
        ));
        index.add_package_version(aeson_2_2);

        index
    }

    #[test]
    fn test_resolve_simple() {
        let index = create_test_index();
        let resolver = Resolver::new(&index);

        let plan = resolver.resolve("text", &VersionConstraint::Any).unwrap();

        assert!(plan.get_version("text").is_some());
        // `base` is a GHC-bundled package: provided by the toolchain, not
        // resolved into the install plan.
        assert!(plan.get_version("base").is_none());
    }

    #[test]
    fn test_resolve_with_constraint() {
        let index = create_test_index();
        let resolver = Resolver::new(&index);

        let plan = resolver
            .resolve(
                "text",
                &VersionConstraint::GreaterThanOrEqual("2.1".parse().unwrap()),
            )
            .unwrap();

        let text_version = plan.get_version("text").unwrap();
        assert_eq!(text_version.to_string(), "2.1.0");
    }

    #[test]
    fn test_resolve_transitive() {
        let index = create_test_index();
        let resolver = Resolver::new(&index);

        let plan = resolver.resolve("aeson", &VersionConstraint::Any).unwrap();

        assert!(plan.get_version("aeson").is_some());
        assert!(plan.get_version("text").is_some());
        // `base` is toolchain-provided and intentionally absent from the plan.
        assert!(plan.get_version("base").is_none());
    }

    #[test]
    fn test_resolve_not_found() {
        let index = create_test_index();
        let resolver = Resolver::new(&index);

        let result = resolver.resolve("nonexistent", &VersionConstraint::Any);
        assert!(matches!(result, Err(ResolveError::PackageNotFound { .. })));
    }

    #[test]
    fn test_resolve_diamond_is_not_a_false_cycle() {
        // A diamond (top -> {left, right}; left -> shared; right -> shared)
        // must resolve, not be misreported as a cycle. Regression for the old
        // detector that treated the flat selection log as a DFS path.
        let mut index = PackageIndex::new();
        index.add_package_version(PackageVersion::new("shared", "1.0".parse().unwrap()));
        let mut left = PackageVersion::new("left", "1.0".parse().unwrap());
        left.add_dependency(Dependency::new("shared"));
        index.add_package_version(left);
        let mut right = PackageVersion::new("right", "1.0".parse().unwrap());
        right.add_dependency(Dependency::new("shared"));
        index.add_package_version(right);
        let mut top = PackageVersion::new("top", "1.0".parse().unwrap());
        top.add_dependency(Dependency::new("left"));
        top.add_dependency(Dependency::new("right"));
        index.add_package_version(top);

        let resolver = Resolver::new(&index);
        let plan = resolver.resolve("top", &VersionConstraint::Any).unwrap();
        assert!(plan.get_version("shared").is_some());
        assert!(plan.get_version("left").is_some());
        assert!(plan.get_version("right").is_some());
    }

    /// GHC 9.14 installs `array-0.5.8.0` against `base-4.22`, but every
    /// `array` release on Hackage requires `base < 4.22` (hx#83). The
    /// installed instance must be usable; without it nothing resolves.
    fn index_with_outdated_bounds() -> PackageIndex {
        let mut index = PackageIndex::new();
        for v in ["0.5.2.0", "0.5.8.0"] {
            let mut array = PackageVersion::new("array", v.parse().unwrap());
            array.add_dependency(Dependency::with_constraint(
                "base",
                VersionConstraint::LessThan("4.22".parse().unwrap()),
            ));
            index.add_package_version(array);
        }
        let mut stm = PackageVersion::new("stm", "2.5.3.1".parse().unwrap());
        stm.add_dependency(Dependency::new("array"));
        index.add_package_version(stm);
        index
    }

    fn base_4_22() -> HashMap<String, Version> {
        HashMap::from([("base".to_string(), "4.22.0.0".parse().unwrap())])
    }

    #[test]
    fn test_hackage_bounds_alone_reject_the_installed_base() {
        let index = index_with_outdated_bounds();
        let config = ResolverConfig {
            installed: base_4_22(),
            ..ResolverConfig::default()
        };
        let resolver = Resolver::with_config(&index, config);
        assert!(resolver.resolve("stm", &VersionConstraint::Any).is_err());
    }

    #[test]
    fn test_installed_instance_skips_its_hackage_bounds() {
        let index = index_with_outdated_bounds();
        let config = ResolverConfig {
            installed: base_4_22(),
            installed_instances: HashMap::from([("array".to_string(), "0.5.8.0".parse().unwrap())]),
            ..ResolverConfig::default()
        };
        let resolver = Resolver::with_config(&index, config);
        let plan = resolver.resolve("stm", &VersionConstraint::Any).unwrap();
        assert_eq!(plan.get_version("array").unwrap().to_string(), "0.5.8.0");
    }

    fn add(index: &mut PackageIndex, name: &str, version: &str, deps: &[(&str, &str)]) {
        let mut pv = PackageVersion::new(name, version.parse().unwrap());
        for (dep, constraint) in deps {
            pv.add_dependency(Dependency::with_constraint(
                *dep,
                crate::version::parse_constraint(constraint).unwrap(),
            ));
        }
        index.add_package_version(pv);
    }

    /// The first requirement that `versions` does not meet, if any: one of
    /// `roots`, or a dependency of one of the versions.
    fn unmet(
        index: &PackageIndex,
        roots: &[Dependency],
        versions: &HashMap<String, Version>,
    ) -> Option<String> {
        let check = |by: &str, dep: &Dependency| match versions.get(&dep.name) {
            Some(version) if dep.matches(version) => None,
            Some(version) => Some(format!(
                "{by} needs {} {}, but the plan has {} {version}",
                dep.name, dep.constraint, dep.name
            )),
            None => Some(format!("{by} needs {}, which is not in the plan", dep.name)),
        };
        roots
            .iter()
            .find_map(|dep| check("the project", dep))
            .or_else(|| {
                versions.iter().find_map(|(name, version)| {
                    let pv = index.get_package_version(name, version)?;
                    pv.dependencies
                        .iter()
                        .find_map(|dep| check(&format!("{name} {version}"), dep))
                })
            })
    }

    fn versions_of(plan: &InstallPlan) -> HashMap<String, Version> {
        plan.packages
            .iter()
            .map(|package| (package.name.clone(), package.version.clone()))
            .collect()
    }

    /// Every dependency of every package in `plan` is in the plan, at a
    /// version the dependency allows.
    fn assert_consistent(index: &PackageIndex, plan: &InstallPlan) {
        if let Some(problem) = unmet(index, &[], &versions_of(plan)) {
            panic!("{problem}");
        }
    }

    /// The versions that met in a lockfile for `pretty-simple` (through
    /// `optparse-applicative` and `process`), as the resolver sees them:
    /// `process`, `unix` and `file-io` with `filepath < 1.5`, and a
    /// `directory` that needs `filepath >= 1.5` from 1.3.11 on.
    fn index_with_filepath_split() -> PackageIndex {
        let mut index = PackageIndex::new();
        add(&mut index, "filepath", "1.4.301.0", &[]);
        add(
            &mut index,
            "filepath",
            "1.5.5.0",
            &[("os-string", ">= 2.0.1")],
        );
        add(&mut index, "os-string", "2.0.10", &[]);
        add(&mut index, "os-string", "2.0.11", &[]);
        let old_filepath = ("filepath", ">= 1.4.100 && < 1.5");
        add(&mut index, "file-io", "0.2.1", &[old_filepath]);
        add(&mut index, "unix", "2.8.8.0", &[old_filepath]);
        add(
            &mut index,
            "directory",
            "1.3.10.1",
            &[("file-io", ">= 0.1.4"), ("unix", ">= 2.8"), old_filepath],
        );
        add(
            &mut index,
            "directory",
            "1.3.11.1",
            &[
                ("file-io", ">= 0.1.4"),
                ("unix", ">= 2.8"),
                ("filepath", ">= 1.5.0 && < 1.6"),
                ("os-string", ">= 2.0.0 && < 2.1"),
            ],
        );
        add(
            &mut index,
            "process",
            "1.6.30.0",
            &[("directory", ">= 1.1 && < 1.4"), old_filepath],
        );
        index
    }

    /// `directory-1.3.11.1` conflicts with the `filepath` selected for
    /// `process`. The resolver undid its latest choice, `os-string`, which
    /// has no part in that, forgot the requirement on `filepath` and went
    /// on: the plan had `directory-1.3.11.1` beside `filepath-1.4.301.0`,
    /// and `os-string` one release behind for no reason.
    #[test]
    fn test_conflicting_requirement_is_not_dropped() {
        let index = index_with_filepath_split();
        let resolver = Resolver::new(&index);

        let plan = resolver
            .resolve("process", &VersionConstraint::Any)
            .unwrap();

        assert_consistent(&index, &plan);
        let version = |name: &str| plan.get_version(name).map(|v| v.to_string());
        assert_eq!(version("filepath").as_deref(), Some("1.4.301.0"));
        assert_eq!(version("directory").as_deref(), Some("1.3.10.1"));
        // Only the rejected `directory` needed it.
        assert_eq!(version("os-string"), None);
    }

    /// The choice to change can lie before choices that have no part in the
    /// conflict: `left` has to go back a release so that `shared` suits
    /// `right`, and `noise`, selected in between, keeps its newest release.
    #[test]
    fn test_backtracks_to_the_choice_that_conflicts() {
        let mut index = PackageIndex::new();
        add(&mut index, "shared", "1.0", &[]);
        add(&mut index, "shared", "2.0", &[]);
        add(&mut index, "left", "1.0", &[("shared", "< 2")]);
        add(&mut index, "left", "2.0", &[("shared", ">= 2")]);
        for version in ["1.0", "2.0", "3.0"] {
            add(&mut index, "noise", version, &[]);
        }
        add(&mut index, "right", "1.0", &[("shared", "< 2")]);
        add(
            &mut index,
            "top",
            "1.0",
            &[("right", ""), ("noise", ""), ("left", "")],
        );
        let resolver = Resolver::new(&index);

        let plan = resolver.resolve("top", &VersionConstraint::Any).unwrap();

        assert_consistent(&index, &plan);
        let version = |name: &str| plan.get_version(name).unwrap().to_string();
        assert_eq!(version("left"), "1.0");
        assert_eq!(version("shared"), "1.0");
        assert_eq!(version("noise"), "3.0");
    }

    /// Requirements that no versions meet together are an error, not a plan
    /// that leaves one of them out.
    #[test]
    fn test_unsolvable_conflict_is_an_error() {
        let mut index = PackageIndex::new();
        add(&mut index, "shared", "1.0", &[]);
        add(&mut index, "shared", "2.0", &[]);
        for version in ["1.0", "2.0"] {
            add(&mut index, "noise", version, &[]);
        }
        add(&mut index, "old", "1.0", &[("shared", "< 2")]);
        add(
            &mut index,
            "new",
            "1.0",
            &[("noise", ""), ("shared", ">= 2")],
        );
        let resolver = Resolver::new(&index);

        let result = resolver.resolve_all(&[Dependency::new("old"), Dependency::new("new")]);

        match result {
            Err(ResolveError::VersionConflict { package, .. }) => assert_eq!(package, "shared"),
            other => panic!("expected a version conflict for shared, got {other:?}"),
        }
    }

    /// Requirements on one package that are pending together are met by
    /// one choice: the newest `shared` that `top` allows is 2.0, which the
    /// project itself rules out.
    #[test]
    fn test_pending_requirements_on_a_package_are_met_together() {
        let mut index = PackageIndex::new();
        for version in ["1.0", "1.5", "2.0"] {
            add(&mut index, "shared", version, &[]);
        }
        add(&mut index, "top", "1.0", &[("shared", ">= 1.5")]);
        let resolver = Resolver::new(&index);
        let below_2 = VersionConstraint::LessThan("2".parse().unwrap());

        let plan = resolver
            .resolve_all(&[
                Dependency::with_constraint("shared", below_2),
                Dependency::new("top"),
            ])
            .unwrap();

        assert_consistent(&index, &plan);
        assert_eq!(plan.get_version("shared").unwrap().to_string(), "1.5");
    }

    /// When no version meets them together, the error names all of them.
    #[test]
    fn test_no_matching_version_names_every_requirement() {
        let mut index = PackageIndex::new();
        for version in ["1.0", "2.0"] {
            add(&mut index, "shared", version, &[]);
        }
        add(&mut index, "top", "1.0", &[("shared", ">= 1.5")]);
        let resolver = Resolver::new(&index);
        let below_2 = VersionConstraint::LessThan("2".parse().unwrap());

        let result = resolver.resolve_all(&[
            Dependency::with_constraint("shared", below_2),
            Dependency::new("top"),
        ]);

        match result {
            Err(ResolveError::NoMatchingVersion {
                package,
                constraint,
                ..
            }) => {
                assert_eq!(package, "shared");
                assert_eq!(constraint.to_string(), ">=1.5 && <2");
            }
            other => panic!("expected no matching version of shared, got {other:?}"),
        }
    }

    /// Whether some combination of versions of `names`, added to `versions`,
    /// meets `roots` and itself.
    fn some_combination_fits(
        index: &PackageIndex,
        names: &[&str],
        roots: &[Dependency],
        versions: &mut HashMap<String, Version>,
    ) -> bool {
        let Some((name, rest)) = names.split_first() else {
            return unmet(index, roots, versions).is_none();
        };
        if some_combination_fits(index, rest, roots, versions) {
            return true;
        }
        let available: Vec<Version> = index
            .get_package(name)
            .map(|package| package.versions_descending().into_iter().cloned().collect())
            .unwrap_or_default();
        for version in available {
            versions.insert(name.to_string(), version);
            if some_combination_fits(index, rest, roots, versions) {
                return true;
            }
        }
        versions.remove(*name);
        false
    }

    /// Numbers that look random and are the same on every run.
    struct Numbers(u64);

    impl Numbers {
        fn below(&mut self, n: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) % n
        }

        fn constraint(&mut self) -> VersionConstraint {
            let version: Version = (1 + self.below(3)).to_string().parse().unwrap();
            match self.below(5) {
                0 => VersionConstraint::Any,
                1 => VersionConstraint::Exact(version),
                2 => VersionConstraint::LessThan(version),
                _ => VersionConstraint::GreaterThanOrEqual(version),
            }
        }
    }

    /// On small indexes the resolver agrees with trying every combination
    /// of versions: it finds a plan exactly when there is one, and its plan
    /// meets every requirement.
    #[test]
    fn test_resolve_all_agrees_with_exhaustive_search() {
        let names = ["a", "b", "c", "d"];
        let mut numbers = Numbers(2026);
        let (mut plans, mut errors) = (0, 0);

        for case in 0..1500 {
            let mut index = PackageIndex::new();
            for name in names {
                for version in 1..=1 + numbers.below(3) {
                    let mut pv = PackageVersion::new(name, version.to_string().parse().unwrap());
                    for _ in 0..numbers.below(3) {
                        let dep = names[numbers.below(4) as usize];
                        pv.add_dependency(Dependency::with_constraint(dep, numbers.constraint()));
                    }
                    index.add_package_version(pv);
                }
            }
            let roots: Vec<Dependency> = (0..1 + numbers.below(2))
                .map(|_| {
                    let name = names[numbers.below(4) as usize];
                    Dependency::with_constraint(name, numbers.constraint())
                })
                .collect();
            let config = ResolverConfig {
                prefer_newest: case % 2 == 0,
                ..ResolverConfig::default()
            };

            let result = Resolver::with_config(&index, config).resolve_all(&roots);

            match result {
                Ok(plan) => {
                    plans += 1;
                    if let Some(problem) = unmet(&index, &roots, &versions_of(&plan)) {
                        panic!("case {case}: {problem}");
                    }
                }
                Err(error) => {
                    errors += 1;
                    assert!(
                        !some_combination_fits(&index, &names, &roots, &mut HashMap::new()),
                        "case {case}: {error}, but some versions fit"
                    );
                }
            }
        }

        // Both outcomes are exercised.
        assert!(
            plans > 150 && errors > 150,
            "{plans} plans, {errors} errors"
        );
    }

    #[test]
    fn test_resolve_no_matching_version() {
        let index = create_test_index();
        let resolver = Resolver::new(&index);

        let result = resolver.resolve(
            "text",
            &VersionConstraint::GreaterThanOrEqual("99.0".parse().unwrap()),
        );
        assert!(matches!(
            result,
            Err(ResolveError::NoMatchingVersion { .. })
        ));
    }
}
