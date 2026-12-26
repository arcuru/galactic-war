use game_system::EventInfo;
use indexmap::IndexMap;
use rand::Rng;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

pub mod app;
pub mod app_config;
pub mod config;
mod game_system;

// Database and models modules
pub mod auth;
pub mod db;
pub mod models;
pub mod persistence;
pub mod user_service;

use crate::config::GalaxyConfig;
use crate::game_system::System;

pub use crate::app::AppState;
pub use crate::app_config::AppConfig;
pub use crate::game_system::{Event, EventCallback, StructureType};

// Re-export database types
pub use crate::auth::*;
pub use crate::db::{Database, PersistenceError};
pub use crate::models::*;
pub use crate::user_service::*;

/// Return the current second since the Unix epoch
pub fn tick() -> usize {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as usize
}

#[derive(Debug, Clone)]
pub struct Galaxy {
    /// Cached configuration for the galaxy
    config: GalaxyConfig,

    /// All the systems in the galaxy
    systems: HashMap<Coords, System>,

    /// The most recent tick
    ///
    /// This is used to ensure that events can only arrive in order
    tick: usize,

    dirty: DirtySystems,
}

#[derive(Debug, Clone, Default)]
struct DirtySystems {
    coords: HashSet<Coords>,
    needs_persist: bool,

    /// In-memory identifier of the last dirty mark, retained after acknowledgement.
    generation: u64,
}

impl DirtySystems {
    fn mark(&mut self, coords: Coords) {
        self.coords.insert(coords);
        self.mark_dirty();
    }

    fn mark_dirty(&mut self) {
        // A replacement galaxy under the same name must not match an older snapshot.
        static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);
        self.generation = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
        self.needs_persist = true;
    }

    fn track<T>(
        &mut self,
        coords: Coords,
        system: &mut System,
        operation: impl FnOnce(&mut System) -> (T, bool),
    ) -> T {
        let before = system.get_current_tick();
        let (result, mutated) = operation(system);
        // Advancing can change the system even when the operation returns an error.
        if mutated || system.get_current_tick() != before {
            self.mark(coords);
        }
        result
    }
}

/// Production of a system.
///
/// Each value is the amount of resources produced per 3600 ticks (hour).
pub type SystemProduction = Resources;

/// Resources in a system.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Resources {
    pub metal: usize,
    pub crew: usize,
    pub water: usize,
}

impl std::ops::Add for Resources {
    type Output = Resources;

    fn add(self, other: Resources) -> Resources {
        Resources {
            metal: self.metal + other.metal,
            crew: self.crew + other.crew,
            water: self.water + other.water,
        }
    }
}

impl std::ops::Sub for Resources {
    type Output = Resources;

    fn sub(self, other: Resources) -> Resources {
        Resources {
            metal: self.metal - other.metal,
            crew: self.crew - other.crew,
            water: self.water - other.water,
        }
    }
}

impl std::ops::Mul<f64> for Resources {
    type Output = Resources;

    fn mul(self, other: f64) -> Resources {
        Resources {
            metal: (self.metal as f64 * other).round() as usize,
            crew: (self.crew as f64 * other).round() as usize,
            water: (self.water as f64 * other).round() as usize,
        }
    }
}

// Order is defined only if all the values are greater/less than the other.
impl std::cmp::PartialOrd for Resources {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        if self.metal > other.metal && self.crew > other.crew && self.water > other.water {
            Some(std::cmp::Ordering::Greater)
        } else if self.metal < other.metal && self.crew < other.crew && self.water < other.water {
            Some(std::cmp::Ordering::Less)
        } else if self.metal == other.metal && self.crew == other.crew && self.water == other.water
        {
            Some(std::cmp::Ordering::Equal)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SystemInfo {
    /// Computed score of the system
    pub score: usize,

    /// Resources in the system.
    pub resources: Resources,

    /// Production of the system.
    ///
    /// Given in units per hour (3600 ticks).
    pub production: SystemProduction,

    /// Structure levels
    pub structures: IndexMap<StructureType, usize>,

    /// Events in flight
    ///
    /// Next resource, unit builds, incoming attacks, etc.
    pub events: Vec<EventInfo>,
}

/// Struct to hold the cost for a build
#[derive(Clone, Debug, Default)]
pub struct Cost {
    pub resources: Resources,
    pub ticks: usize,
}

impl Cost {
    /// Create a Cost from a HashMap
    ///
    /// This converts the format seen in the config files to an actual Cost struct
    pub fn from_map(cost: &HashMap<String, usize>) -> Cost {
        Cost {
            resources: Resources {
                metal: *cost.get("metal").unwrap_or(&0),
                water: *cost.get("water").unwrap_or(&0),
                crew: *cost.get("crew").unwrap_or(&0),
            },
            ticks: *cost.get("ticks").unwrap_or(&0),
        }
    }
}

impl std::ops::Mul<f64> for Cost {
    type Output = Cost;

    fn mul(self, rhs: f64) -> Self::Output {
        Cost {
            resources: self.resources * rhs,
            ticks: (self.ticks as f64 * rhs).round() as usize,
        }
    }
}

/// Info for a specific structure
///
/// Lots of details are optional, as they don't all apply to all structures
#[derive(Clone, Debug, Default)]
pub struct StructureInfo {
    /// Level of the structure.
    pub level: usize,
    /// Production of the structure, if any.
    pub production: Option<SystemProduction>,
    /// Things that this structure can build, if any.
    pub builds: Option<IndexMap<StructureType, Cost>>,
}

/// Info to use in return values
///
/// Stores SystemInfo and StructureInfo
/// TODO: Is this really the best approach? If it's just two types, may want to just split the API.
#[derive(Clone, Debug)]
pub enum Details {
    System(SystemInfo),
    Structure(StructureInfo),
}

impl Galaxy {
    /// Create a new Galaxy
    ///
    /// Uses a custom configuration struct to set up all the details
    pub fn new(config: GalaxyConfig, initial_tick: usize) -> Self {
        let mut systems = HashMap::new();
        let mut rng = rand::thread_rng();
        for _ in 0..config.system_count {
            // Create a new island at a random location in the 2d space
            let x: usize = rng.gen_range(0..=config.size.x);
            let y: usize = rng.gen_range(0..=config.size.y);
            if systems.contains_key(&(x, y).into()) {
                // Already have a system here, try again
                continue;
            }
            let system = System::new(initial_tick, &config.systems, &config);
            systems.insert((x, y).into(), system);
        }
        Self::from_systems(config, initial_tick, systems)
    }

    /// Assemble a galaxy from existing systems without generating new ones.
    pub(crate) fn from_systems(
        config: GalaxyConfig,
        tick: usize,
        systems: HashMap<Coords, System>,
    ) -> Self {
        Self {
            config,
            systems,
            tick,
            dirty: DirtySystems::default(),
        }
    }

    /// Retrieve the details of a system, possibly scoped to a specific structure
    pub fn get_details(
        &mut self,
        tick: usize,
        coords: Coords,
        structure: Option<StructureType>,
    ) -> Result<Details, String> {
        self.update_tick(tick)?;
        let system = self.systems.get_mut(&coords).unwrap();
        self.dirty.track(coords, system, |system| {
            (system.get_details(tick, &self.config, structure), false)
        })
    }

    /// Get a pointer to the Config
    pub fn get_config(&self) -> &GalaxyConfig {
        &self.config
    }

    /// Return basic stats about the Galaxy
    pub fn stats(&mut self, tick: usize) -> Result<String, String> {
        self.update_tick(tick)?;

        let mut stats = format!("System count: {}\n", self.config.system_count);
        for (&coords, system) in &mut self.systems {
            self.dirty.track(coords, system, |system| {
                stats.push_str(&format!(
                    "System at {:?} has score {} and metal {}\n",
                    coords,
                    system.score(tick, &self.config),
                    system.metal(tick, &self.config),
                ));
                ((), false)
            });
        }
        Ok(stats)
    }

    /// Retrieve the full list of systems
    pub fn systems(&self) -> &HashMap<Coords, System> {
        &self.systems
    }

    pub fn systems_mut(&mut self) -> &mut HashMap<Coords, System> {
        &mut self.systems
    }

    /// Build a structure in a system
    pub fn build(
        &mut self,
        tick: usize,
        coords: Coords,
        structure: StructureType,
    ) -> Result<Event, String> {
        self.update_tick(tick)?;
        let system = self.systems.get_mut(&coords).unwrap();
        self.dirty.track(coords, system, |system| {
            let result = system.build(tick, &self.config, structure);
            let mutated = result.is_ok();
            (result, mutated)
        })
    }

    /// Update the current tick, and verify we are not going back in time
    fn update_tick(&mut self, tick: usize) -> Result<(), String> {
        if tick < self.tick {
            return Err("Tick is out of order".to_string());
        }
        self.tick = tick;
        Ok(())
    }

    /// Mark a system for persistence.
    pub fn mark_system_dirty(&mut self, coords: Coords) {
        self.dirty.mark(coords);
    }

    pub fn get_dirty_systems(&self) -> &HashSet<Coords> {
        &self.dirty.coords
    }

    pub fn needs_persist(&self) -> bool {
        self.dirty.needs_persist
    }

    pub fn clear_dirty_flag(&mut self) {
        self.dirty.coords.clear();
        self.dirty.needs_persist = false;
    }

    pub fn mark_all_dirty(&mut self) {
        self.dirty.coords.extend(self.systems.keys().copied());
        self.dirty.mark_dirty();
    }

    /// Replace the systems and clear change tracking.
    pub fn replace_systems(&mut self, systems: HashMap<Coords, System>) {
        self.systems = systems;
        self.clear_dirty_flag();
    }

    /// Get the current tick for database operations
    pub fn get_tick(&self) -> usize {
        self.tick
    }

    /// Create a new system for a user at a random available location
    pub fn create_user_system(&mut self, tick: usize) -> Option<Coords> {
        let (coords, system) = self.prepare_user_system(tick)?;
        self.systems.insert(coords, system);
        self.mark_system_dirty(coords);
        Some(coords)
    }

    /// Prepare a starting system without changing the map or its dirty state.
    pub(crate) fn prepare_user_system(&self, tick: usize) -> Option<(Coords, System)> {
        let mut rng = rand::thread_rng();
        let max_attempts = 1000;

        for _ in 0..max_attempts {
            let x: usize = rng.gen_range(0..=self.config.size.x);
            let y: usize = rng.gen_range(0..=self.config.size.y);
            let coords = (x, y).into();

            if !self.systems.contains_key(&coords) {
                let system = System::new(tick, &self.config.systems, &self.config);
                return Some((coords, system));
            }
        }

        None // No available location found
    }

    /// Get all systems owned by a specific user (via coordinates)
    pub fn get_user_systems(&self, user_owned_coords: &[Coords]) -> HashMap<Coords, &System> {
        let mut user_systems = HashMap::new();
        for &coords in user_owned_coords {
            if let Some(system) = self.systems.get(&coords) {
                user_systems.insert(coords, system);
            }
        }
        user_systems
    }

    /// Get a mutable reference to a specific user system
    pub fn get_user_system_mut(
        &mut self,
        coords: Coords,
        user_owned_coords: &[Coords],
    ) -> Option<&mut System> {
        if user_owned_coords.contains(&coords) {
            self.systems.get_mut(&coords)
        } else {
            None
        }
    }

    /// Check if a user can access a specific system
    pub fn can_user_access_system(&self, coords: Coords, user_owned_coords: &[Coords]) -> bool {
        user_owned_coords.contains(&coords)
    }
}

/// Coords for systems
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Coords {
    pub x: usize,
    pub y: usize,
}

impl From<(usize, usize)> for Coords {
    fn from(coords: (usize, usize)) -> Self {
        Coords {
            x: coords.0,
            y: coords.1,
        }
    }
}
