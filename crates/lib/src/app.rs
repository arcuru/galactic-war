use crate::{Coords, Details, Event, Galaxy, SystemInfo, config::GalaxyConfig};

use crate::{
    app_config::AppConfig,
    db::Database,
    persistence::{PersistenceConfig, PersistenceManager},
};

use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::Mutex;

/// Application state manager that coordinates between in-memory state and persistence
#[derive(Debug)]
pub struct AppState {
    persistence_manager: Option<PersistenceManager>,
    /// Galaxy storage
    galaxies: Arc<Mutex<HashMap<String, Galaxy>>>,
}

impl AppState {
    /// Initialize the application state with optional persistence
    pub async fn new() -> Result<Self, Box<dyn std::error::Error>> {
        Self::new_with_config(None).await
    }

    /// Initialize with optional configuration file path
    pub async fn new_with_config(
        config_path: Option<&str>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let app_config = AppConfig::load_from_file_and_env(config_path)?;

        if app_config.persistence.enabled {
            log::info!("Initializing with database persistence");

            // Create database connection
            let database = Database::new().await?;

            // Configure persistence settings from unified config
            let config = PersistenceConfig {
                auto_save_interval: app_config.persistence.auto_save_interval,
                shutdown_timeout: app_config.persistence.shutdown_timeout,
                enabled: app_config.persistence.enabled,
                write_coalescing: app_config.persistence.write_coalescing,
                coalescing_delay_ms: app_config.persistence.coalescing_delay_ms,
            };

            log::info!(
                "Persistence config: auto_save_interval={}s, write_coalescing={}, coalescing_delay={}ms",
                config.auto_save_interval,
                config.write_coalescing,
                config.coalescing_delay_ms
            );

            Self::with_database(database, config).await
        } else {
            log::info!("Persistence disabled via configuration");
            Ok(Self {
                persistence_manager: None,
                galaxies: Arc::new(Mutex::new(HashMap::new())),
            })
        }
    }

    /// Initialize with an explicit database, without reading environment variables.
    pub async fn with_database(
        database: Database,
        config: PersistenceConfig,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let galaxies = Arc::new(Mutex::new(HashMap::new()));
        let persistence_manager =
            PersistenceManager::new(database, config, Arc::downgrade(&galaxies)).await?;
        let app_state = Self {
            persistence_manager: Some(persistence_manager),
            galaxies,
        };

        if let Err(e) = app_state.load_all_galaxies().await {
            log::error!("Failed to load galaxies at startup: {}", e);
        }

        Ok(app_state)
    }

    /// Create a test instance without persistence (for testing)
    #[cfg(test)]
    pub async fn new_test() -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            persistence_manager: None,
            galaxies: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    /// Create a new galaxy
    pub async fn create_galaxy(
        &self,
        galaxy_name: &str,
        config: &GalaxyConfig,
        initial_tick: usize,
    ) -> Result<String, String> {
        let pm = {
            let mut galaxies = self.galaxies.lock().await;
            if galaxies.contains_key(galaxy_name) {
                return Err(format!("Galaxy {galaxy_name} already exists in memory"));
            }
            let Some(pm) = &self.persistence_manager else {
                galaxies.insert(
                    galaxy_name.to_string(),
                    Galaxy::new(config.clone(), initial_tick),
                );
                return Ok(format!("Galaxy {galaxy_name} created"));
            };
            pm
        };

        let (galaxy, outcome) = if pm
            .galaxy_exists_in_db(galaxy_name)
            .await
            .map_err(|e| format!("Database error checking galaxy {galaxy_name}: {e}"))?
        {
            let galaxy = pm
                .load_galaxy(galaxy_name)
                .await
                .map_err(|e| format!("Database error while loading galaxy {galaxy_name}: {e}"))?
                .ok_or_else(|| {
                    format!("Galaxy {galaxy_name} exists in database but failed to load")
                })?;
            (galaxy, "loaded from database")
        } else {
            let galaxy = pm
                .database()
                .create_galaxy_with_config(galaxy_name, config, initial_tick)
                .await
                .map_err(|e| format!("Failed to create galaxy {galaxy_name} in database: {e}"))?;
            (galaxy, "created")
        };

        // A concurrent lookup may already have loaded the committed galaxy.
        self.galaxies
            .lock()
            .await
            .entry(galaxy_name.to_string())
            .or_insert(galaxy);
        Ok(format!("Galaxy {galaxy_name} {outcome}"))
    }

    /// Get galaxy details with auto-loading from database if not in memory
    pub async fn get_galaxy_details(
        &self,
        galaxy_name: &str,
        tick: usize,
        coords: Coords,
        structure: Option<crate::StructureType>,
    ) -> Result<Details, String> {
        // Try to get from memory first
        {
            let mut galaxies = self.galaxies.lock().await;
            if let Some(galaxy) = galaxies.get_mut(galaxy_name) {
                return galaxy.get_details(tick, coords, structure);
            }
        }

        if let Some(ref pm) = self.persistence_manager {
            // Try to load from database
            match pm.load_galaxy(galaxy_name).await {
                Ok(Some(galaxy)) => {
                    let mut galaxies = self.galaxies.lock().await;
                    // A galaxy published while loading may already contain a new colony.
                    galaxies
                        .entry(galaxy_name.to_string())
                        .or_insert(galaxy)
                        .get_details(tick, coords, structure)
                }
                Ok(None) => Err(format!("Galaxy '{}' not found in database", galaxy_name)),
                Err(e) => Err(format!("Database error loading galaxy: {}", e)),
            }
        } else {
            Err(format!(
                "Galaxy '{}' not found and persistence not available",
                galaxy_name
            ))
        }
    }

    /// Build a structure with auto-persistence
    pub async fn build_structure(
        &self,
        galaxy_name: &str,
        tick: usize,
        coords: Coords,
        structure: crate::StructureType,
    ) -> Result<Event, String> {
        // Ensure galaxy is loaded
        self.ensure_galaxy_loaded(galaxy_name).await?;

        let mut galaxies = self.galaxies.lock().await;
        if let Some(galaxy) = galaxies.get_mut(galaxy_name) {
            galaxy.build(tick, coords, structure)
        } else {
            Err(format!("Galaxy '{}' not found", galaxy_name))
        }
    }

    /// Get galaxy stats with auto-loading
    pub async fn get_galaxy_stats(&self, galaxy_name: &str, tick: usize) -> Result<String, String> {
        // Ensure galaxy is loaded
        self.ensure_galaxy_loaded(galaxy_name).await?;

        let mut galaxies = self.galaxies.lock().await;
        if let Some(galaxy) = galaxies.get_mut(galaxy_name) {
            galaxy.stats(tick)
        } else {
            Err(format!("Galaxy '{}' not found", galaxy_name))
        }
    }

    /// Manually save all dirty galaxies
    pub async fn save_all(&self) -> Result<usize, String> {
        if let Some(ref pm) = self.persistence_manager {
            let result = {
                let mut galaxies = self.galaxies.lock().await;
                pm.save_all_dirty(&mut galaxies).await
            };
            match result {
                Ok(count) => {
                    log::info!("Manually saved {} galaxies", count);
                    Ok(count)
                }
                Err(e) => Err(format!("Failed to save galaxies: {}", e)),
            }
        } else {
            Ok(0)
        }
    }

    /// List all galaxies (from memory and database)
    pub async fn list_galaxies(&self) -> Vec<String> {
        let mut galaxies = Vec::new();

        // Get galaxies from memory
        {
            let memory_galaxies = self.galaxies.lock().await;
            galaxies.extend(memory_galaxies.keys().cloned());
        }

        if let Some(ref pm) = self.persistence_manager {
            // Get galaxies from database
            match pm.database().list_galaxy_names().await {
                Ok(db_galaxies) => {
                    galaxies.extend(db_galaxies);
                    log::debug!("Found {} galaxies in database", galaxies.len());
                }
                Err(e) => {
                    log::error!("Failed to list galaxies from database: {}", e);
                }
            }
        }

        galaxies.sort();
        galaxies.dedup();
        galaxies
    }

    /// Load all existing galaxies from database into memory
    async fn load_all_galaxies(&self) -> Result<(), String> {
        if let Some(ref pm) = self.persistence_manager {
            // Get list of all galaxy names from database
            let galaxy_names = match pm.database().list_galaxy_names().await {
                Ok(names) => names,
                Err(e) => {
                    return Err(format!("Failed to list galaxy names from database: {}", e));
                }
            };

            let total_count = galaxy_names.len();
            log::info!("Loading {} galaxies from database...", total_count);
            let mut loaded_count = 0;

            // Load each galaxy
            for galaxy_name in galaxy_names {
                match pm.load_galaxy(&galaxy_name).await {
                    Ok(Some(galaxy)) => {
                        let mut galaxies = self.galaxies.lock().await;
                        galaxies.insert(galaxy_name.clone(), galaxy);
                        loaded_count += 1;
                        log::debug!("Loaded galaxy: {}", galaxy_name);
                    }
                    Ok(None) => {
                        log::warn!(
                            "Galaxy '{}' exists in database but failed to load",
                            galaxy_name
                        );
                    }
                    Err(e) => {
                        log::error!("Failed to load galaxy '{}': {}", galaxy_name, e);
                    }
                }
            }

            log::info!(
                "Successfully loaded {}/{} galaxies",
                loaded_count,
                total_count
            );
            Ok(())
        } else {
            log::debug!("No persistence manager available, skipping galaxy loading");
            Ok(())
        }
    }

    /// Ensure a galaxy is loaded into memory
    async fn ensure_galaxy_loaded(&self, galaxy_name: &str) -> Result<(), String> {
        // Check if already in memory
        {
            let galaxies = self.galaxies.lock().await;
            if galaxies.contains_key(galaxy_name) {
                return Ok(());
            }
        }

        if let Some(ref pm) = self.persistence_manager {
            // Try to load from database
            match pm.load_galaxy(galaxy_name).await {
                Ok(Some(galaxy)) => {
                    let mut galaxies = self.galaxies.lock().await;
                    galaxies.entry(galaxy_name.to_string()).or_insert(galaxy);
                    Ok(())
                }
                Ok(None) => Err(format!("Galaxy '{}' not found in database", galaxy_name)),
                Err(e) => Err(format!("Database error loading galaxy: {}", e)),
            }
        } else {
            Err(format!("Galaxy '{}' not found in memory", galaxy_name))
        }
    }

    /// Gracefully shutdown the application
    pub async fn shutdown(self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(persistence_manager) = self.persistence_manager {
            log::info!("Shutting down persistence manager...");
            persistence_manager.shutdown().await?;
        }

        Ok(())
    }

    /// Gracefully shutdown without consuming self (for signal handlers)
    pub async fn shutdown_gracefully(&self) -> Result<(), String> {
        // Save all dirty galaxies first
        self.save_all().await?;

        if let Some(ref pm) = self.persistence_manager {
            log::info!("Shutting down persistence manager...");
            if let Err(e) = pm.shutdown().await {
                log::error!("Error shutting down persistence manager: {}", e);
                return Err(format!("Persistence shutdown error: {}", e));
            }
        }

        Ok(())
    }

    /// Retrieve the details of a system
    pub async fn system_info(&self, galaxy: &str, coords: Coords) -> Result<SystemInfo, String> {
        let dets = self
            .get_galaxy_details(galaxy, crate::tick(), coords, None)
            .await?;
        match dets {
            Details::System(info) => Ok(info),
            _ => Err("Unexpected Details type".to_string()),
        }
    }

    /// Get direct access to galaxy storage for binary use (legacy compatibility)
    pub fn galaxies(&self) -> &Arc<Mutex<HashMap<String, Galaxy>>> {
        &self.galaxies
    }

    /// Get a reference to the database (if persistence is enabled)
    pub fn database(&self) -> Option<&Database> {
        self.persistence_manager.as_ref().map(|pm| pm.database())
    }

    /// Create a user system in a galaxy safely without holding locks across awaits
    pub async fn create_user_system_in_galaxy(
        &self,
        galaxy_name: &str,
        tick: usize,
    ) -> Result<(Coords, SystemInfo), String> {
        // First, try to find available coordinates and create the system
        let (coords, system_info) = {
            let mut galaxies = self.galaxies.lock().await;
            if let Some(galaxy) = galaxies.get_mut(galaxy_name) {
                if let Some(coords) = galaxy.create_user_system(tick) {
                    let system = galaxy.systems.get_mut(&coords).unwrap();
                    (coords, system.snapshot(tick, &galaxy.config))
                } else {
                    return Err("Galaxy is full - no space for new systems".to_string());
                }
            } else {
                return Err(format!("Galaxy '{}' not found", galaxy_name));
            }
        };
        // Lock is now released, safe to return
        Ok((coords, system_info))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::GalaxyConfig;

    fn create_test_config() -> GalaxyConfig {
        GalaxyConfig {
            system_count: 5,
            size: crate::config::GalaxySize { x: 10, y: 10 },
            systems: crate::config::SystemConfig::default(),
        }
    }

    #[tokio::test]
    async fn allocated_system_matches_same_tick_details() {
        use crate::{Resources, StructureType};

        const NAME: &str = "allocation";
        const INITIAL: usize = 42;
        const ALLOCATION: usize = 50;
        let app = AppState::new_test().await.unwrap();
        let mut rules: GalaxyConfig =
            serde_yaml::from_str(include_str!("../../bin/galaxies/blitz.yaml")).unwrap();
        rules.system_count = 0;
        rules.size = crate::config::GalaxySize { x: 0, y: 0 };
        app.create_galaxy(NAME, &rules, INITIAL).await.unwrap();

        let (coords, allocated) = app
            .create_user_system_in_galaxy(NAME, ALLOCATION)
            .await
            .unwrap();
        {
            let mut galaxies = app.galaxies.lock().await;
            let galaxy = galaxies.get_mut(NAME).unwrap();
            assert_eq!(galaxy.get_tick(), INITIAL);
            assert_eq!(galaxy.systems()[&coords].get_current_tick(), ALLOCATION);
            assert!(galaxy.needs_persist());
            assert_eq!(*galaxy.get_dirty_systems(), [coords].into());
            galaxy.clear_dirty_flag();
        }

        let Details::System(details) = app
            .get_galaxy_details(NAME, ALLOCATION, coords, None)
            .await
            .unwrap()
        else {
            panic!("expected system details");
        };
        assert_eq!(details.score, allocated.score);
        assert_eq!(details.score, 1);
        assert_eq!(details.resources, allocated.resources);
        assert_eq!(
            details.resources,
            Resources {
                metal: 225,
                crew: 200,
                water: 250,
            }
        );
        assert_eq!(details.production, allocated.production);
        assert_eq!(
            details.production,
            Resources {
                metal: 6,
                crew: 5,
                water: 7,
            }
        );
        assert!(details.structures.iter().eq(allocated.structures.iter()));
        assert_eq!(
            details.structures.into_iter().collect::<Vec<_>>(),
            [
                (StructureType::Colony, 1),
                (StructureType::Hatchery, 0),
                (StructureType::AsteroidMine, 0),
                (StructureType::WaterHarvester, 0),
                (StructureType::StorageDepot, 0),
            ]
        );
        assert!(details.events.is_empty() && allocated.events.is_empty());

        let galaxies = app.galaxies.lock().await;
        let galaxy = &galaxies[NAME];
        assert_eq!(galaxy.get_tick(), ALLOCATION);
        assert_eq!(galaxy.systems()[&coords].get_current_tick(), ALLOCATION);
        assert!(!galaxy.needs_persist());
        assert!(galaxy.get_dirty_systems().is_empty());
    }

    #[tokio::test]
    async fn test_app_state_creation() {
        let app_state = AppState::new_test().await;
        assert!(app_state.is_ok());
    }

    #[tokio::test]
    async fn test_galaxy_creation_and_listing() {
        let app_state = AppState::new_test().await.unwrap();
        let config = create_test_config();

        // Create a test galaxy
        let result = app_state.create_galaxy("test_galaxy", &config, 0).await;
        assert!(result.is_ok());

        // List galaxies should include our new galaxy
        let galaxies = app_state.list_galaxies().await;
        assert!(galaxies.contains(&"test_galaxy".to_string()));
    }

    #[tokio::test]
    async fn test_galaxy_operations() {
        let app_state = AppState::new_test().await.unwrap();
        let config = create_test_config();

        // Create galaxy
        app_state
            .create_galaxy("ops_test", &config, 0)
            .await
            .unwrap();

        // Get a valid coordinate by checking the galaxy's systems
        let coords = {
            let galaxies = app_state.galaxies.lock().await;
            let galaxy = galaxies.get("ops_test").unwrap();
            *galaxy.systems().keys().next().unwrap()
        };

        // Test getting galaxy details
        let details = app_state
            .get_galaxy_details("ops_test", 100, coords, None)
            .await;
        assert!(details.is_ok());

        // Test getting galaxy stats
        let stats = app_state.get_galaxy_stats("ops_test", 100).await;
        assert!(stats.is_ok());
    }

    fn one_site_config() -> GalaxyConfig {
        serde_yaml::from_str(
            "system_count: 1
size: { x: 0, y: 0 }
systems:
  structures: { colony: { starting_level: 2 } }
  resources: { metal: 23, crew: 17, water: 31 }",
        )
        .unwrap()
    }

    fn assert_initial_snapshot(galaxy: &Galaxy, rules: &GalaxyConfig) {
        use crate::{Resources, StructureType};

        assert!(!galaxy.needs_persist());
        assert!(galaxy.get_dirty_systems().is_empty());
        assert_eq!(
            serde_yaml::to_value(galaxy.get_config()).unwrap(),
            serde_yaml::to_value(rules).unwrap(),
        );
        assert_eq!(galaxy.get_tick(), 42);
        assert_eq!(galaxy.systems().len(), 1);
        let system = &galaxy.systems()[&Coords { x: 0, y: 0 }];
        assert_eq!(system.get_current_tick(), 42);
        assert_eq!(system.get_structures(), [(StructureType::Colony, 2)]);
        assert_eq!(
            system.get_resources(),
            Resources {
                metal: 23,
                crew: 17,
                water: 31,
            },
        );
    }

    async fn check_generated_site_reopens(
        options: sqlx::sqlite::SqliteConnectOptions,
        via_app: bool,
    ) {
        let url = format!("sqlite:{}", options.get_filename().display());
        let db = Database::connect(&url).await.unwrap();
        let rules = one_site_config();
        let persistence = PersistenceConfig {
            enabled: false,
            ..Default::default()
        };
        if via_app {
            let app = AppState::with_database(db.clone(), persistence.clone())
                .await
                .unwrap();
            app.create_galaxy("generated", &rules, 42).await.unwrap();
            assert_initial_snapshot(&app.galaxies.lock().await["generated"], &rules);
            app.shutdown_gracefully().await.unwrap();
        } else {
            let galaxy = db
                .create_galaxy_with_config("generated", &rules, 42)
                .await
                .unwrap();
            assert_initial_snapshot(&galaxy, &rules);
        }
        db.close().await;

        let db = Database::connect(&url).await.unwrap();
        let app = AppState::with_database(db.clone(), persistence)
            .await
            .unwrap();
        assert_initial_snapshot(&app.galaxies.lock().await["generated"], &rules);
        app.shutdown().await.unwrap();
        db.close().await;
    }

    // Inspect without running the simulation or marking systems dirty.
    #[sqlx::test(migrations = false)]
    async fn generated_site_reopens_after_app_creation(
        _pool_options: sqlx::sqlite::SqlitePoolOptions,
        options: sqlx::sqlite::SqliteConnectOptions,
    ) {
        check_generated_site_reopens(options, true).await;
    }

    #[sqlx::test(migrations = false)]
    async fn generated_site_reopens_after_database_creation(
        _pool_options: sqlx::sqlite::SqlitePoolOptions,
        options: sqlx::sqlite::SqliteConnectOptions,
    ) {
        check_generated_site_reopens(options, false).await;
    }

    #[tokio::test]
    async fn failed_initial_snapshot_rolls_back_and_can_be_retried() {
        let db = Database::new_test().await.unwrap();
        let app = AppState::with_database(
            db.clone(),
            PersistenceConfig {
                enabled: false,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        sqlx::query(
            "CREATE TRIGGER reject_structure BEFORE INSERT ON structures
             BEGIN SELECT RAISE(ABORT, 'initial structure rejected'); END",
        )
        .execute(db.pool())
        .await
        .unwrap();

        let rules = one_site_config();
        let error = app.create_galaxy("retry", &rules, 42).await.unwrap_err();
        assert!(error.contains("initial structure rejected"), "{error}");
        assert!(!app.galaxies.lock().await.contains_key("retry"));
        assert!(!db.galaxy_exists("retry").await.unwrap());
        assert!(db.get_systems("retry").await.unwrap().is_empty());

        sqlx::query("DROP TRIGGER reject_structure")
            .execute(db.pool())
            .await
            .unwrap();
        app.create_galaxy("retry", &rules, 42).await.unwrap();
        assert_initial_snapshot(&db.load_galaxy("retry").await.unwrap().unwrap(), &rules);
        app.shutdown().await.unwrap();
        db.close().await;
    }

    // SQLx supplies a disposable file; Database runs the usual startup migrations.
    #[sqlx::test(migrations = false)]
    async fn saved_galaxy_survives_reopen(
        _pool_options: sqlx::sqlite::SqlitePoolOptions,
        options: sqlx::sqlite::SqliteConnectOptions,
    ) {
        use crate::{StructureType, UserService, config::StructureConfig};

        let url = format!("sqlite:{}", options.get_filename().display());
        let galaxy_name = "reopen";
        let tick = crate::tick();
        let mut rules = GalaxyConfig::default();
        rules.systems.structures.insert(
            "colony".into(),
            StructureConfig {
                starting_level: 1,
                ..Default::default()
            },
        );
        let persistence = PersistenceConfig {
            // Exercise the explicit shutdown save without a background writer.
            enabled: false,
            ..Default::default()
        };

        let (user_id, account_id, coords, saved_tick) = {
            let db = Database::connect(&url).await.unwrap();
            let app = AppState::with_database(db.clone(), persistence.clone())
                .await
                .unwrap();
            app.create_galaxy(galaxy_name, &rules, tick).await.unwrap();
            let users = UserService::new(db.clone());
            let user = users
                .auth()
                .register_user("ReopenPlayer", "reopen@example.invalid", "reopen-only")
                .await
                .unwrap();
            let (account, coords) = users
                .join_galaxy(user.id, galaxy_name, "ReopenPilot", &app)
                .await
                .unwrap();

            let saved_tick =
                app.galaxies().lock().await[galaxy_name].systems()[&coords].get_current_tick() + 1;
            app.get_galaxy_details(galaxy_name, saved_tick, coords, None)
                .await
                .unwrap();
            app.shutdown_gracefully().await.unwrap();
            drop(users);
            drop(app);
            db.close().await;
            (user.id, account.id, coords, saved_tick)
        };

        let db = Database::connect(&url).await.unwrap();
        let app = AppState::with_database(db.clone(), persistence)
            .await
            .unwrap();
        {
            let galaxies = app.galaxies().lock().await;
            let galaxy = galaxies.get(galaxy_name).expect("galaxy loaded at startup");
            assert_eq!(galaxy.get_tick(), saved_tick);
            let system = galaxy.systems().get(&coords).expect("home system loaded");
            assert_eq!(system.get_current_tick(), saved_tick);
            assert_eq!(system.get_structures(), vec![(StructureType::Colony, 1)]);
        }
        let users = UserService::new(db.clone());
        let account = users
            .get_user_galaxy_account(user_id, galaxy_name)
            .await
            .unwrap()
            .expect("galaxy account restored");
        assert_eq!(account.id, account_id);
        assert_eq!(account.account_name, "ReopenPilot");
        assert_eq!(
            users.get_user_systems_coords(account.id).await.unwrap(),
            [coords]
        );

        drop(users);
        app.shutdown().await.unwrap();
        db.close().await;
    }

    // SQLx supplies a disposable file; no background writer or wall-clock ticks.
    #[sqlx::test(migrations = false)]
    async fn advanced_systems_survive_reopen(
        _pool_options: sqlx::sqlite::SqlitePoolOptions,
        options: sqlx::sqlite::SqliteConnectOptions,
    ) {
        use crate::{EventCallback, Resources, StructureType, System};

        const A: Coords = Coords { x: 0, y: 0 };
        const B: Coords = Coords { x: 1, y: 0 };
        const MINE: StructureType = StructureType::AsteroidMine;
        const COMPLETION: usize = 100;
        const DEBITED: Resources = Resources {
            metal: 215,
            crew: 190,
            water: 240,
        };

        type EventState = (usize, EventCallback, Option<StructureType>);

        fn mine_state(galaxy: &Galaxy) -> (Resources, usize, Vec<EventState>) {
            let system = &galaxy.systems()[&B];
            let level = system
                .get_structures()
                .into_iter()
                .find(|(kind, _)| *kind == MINE)
                .unwrap()
                .1;
            let events = system
                .get_events()
                .iter()
                .map(|event| (event.completion, event.action.clone(), event.structure))
                .collect();
            (system.get_resources(), level, events)
        }

        enum Advance {
            Read,
            RejectBuild,
            Stats,
        }

        let url = format!("sqlite:{}", options.get_filename().display());
        let mut rules: GalaxyConfig =
            serde_yaml::from_str(include_str!("../../bin/galaxies/blitz.yaml")).unwrap();
        rules.system_count = 0;
        rules.size.x = 1;
        rules.size.y = 0;
        let persistence = PersistenceConfig {
            enabled: false,
            ..Default::default()
        };

        for (name, read_a, advance, a_tick, dirty) in [
            ("target_only", false, Advance::Read, 0, &[B][..]),
            ("other_first", true, Advance::Read, 99, &[A, B][..]),
            ("rejected_build", false, Advance::RejectBuild, 0, &[B][..]),
            ("stats_catch_up", true, Advance::Stats, 99, &[B][..]),
        ] {
            let db = Database::connect(&url).await.unwrap();
            let app = AppState::with_database(db.clone(), persistence.clone())
                .await
                .unwrap();
            app.create_galaxy(name, &rules, 0).await.unwrap();
            {
                let mut galaxies = app.galaxies().lock().await;
                let galaxy = galaxies.get_mut(name).unwrap();
                for coords in [A, B] {
                    galaxy
                        .systems_mut()
                        .insert(coords, System::new(0, &rules.systems, &rules));
                }
                galaxy.mark_all_dirty();
            }
            assert_eq!(app.save_all().await.unwrap(), 1);
            app.build_structure(name, 0, B, MINE).await.unwrap();
            assert_eq!(app.save_all().await.unwrap(), 1, "{name}: same-tick build");

            if read_a {
                app.get_galaxy_details(name, 99, A, None).await.unwrap();
            }
            match advance {
                Advance::Read => {
                    app.get_galaxy_details(name, 99, B, None).await.unwrap();
                }
                Advance::RejectBuild => assert_eq!(
                    app.build_structure(name, 99, B, MINE).await.unwrap_err(),
                    "Already building a structure"
                ),
                Advance::Stats => {
                    // Persist A first so stats at the same galaxy tick must save only B.
                    assert_eq!(app.save_all().await.unwrap(), 1);
                    app.get_galaxy_stats(name, 99).await.unwrap();
                }
            }

            let pending_dirty = app.galaxies().lock().await[name]
                .get_dirty_systems()
                .clone();
            let saved = app.save_all().await.unwrap();
            let mut live = app.galaxies().lock().await[name].clone();
            drop(app);
            db.close().await;

            let db = Database::connect(&url).await.unwrap();
            let app = AppState::with_database(db.clone(), persistence.clone())
                .await
                .unwrap();
            {
                let galaxies = app.galaxies().lock().await;
                let loaded = &galaxies[name];
                let ticks = |g: &Galaxy| {
                    [
                        g.get_tick(),
                        g.systems()[&A].get_current_tick(),
                        g.systems()[&B].get_current_tick(),
                    ]
                };
                assert_eq!(ticks(loaded), [99, a_tick, 99], "{name}: reopened ticks");
                assert_eq!(ticks(&live), ticks(loaded), "{name}: live ticks");
                assert_eq!(
                    mine_state(loaded),
                    mine_state(&live),
                    "{name}: pending state"
                );
                assert_eq!(
                    mine_state(loaded),
                    (
                        DEBITED,
                        0,
                        vec![(COMPLETION, EventCallback::Build, Some(MINE))]
                    ),
                    "{name}: pending debit and event"
                );
            }
            assert_eq!(saved, 1, "{name}: save after advance");
            assert_eq!(
                pending_dirty,
                dirty.iter().copied().collect(),
                "{name}: sparse save"
            );

            assert_eq!(
                app.get_galaxy_details(name, 98, B, None).await.unwrap_err(),
                "Tick is out of order"
            );
            app.get_galaxy_details(name, 99, B, None).await.unwrap();
            assert_eq!(
                app.build_structure(name, 99, B, MINE).await.unwrap_err(),
                "Already building a structure"
            );
            if matches!(advance, Advance::Stats) {
                app.get_galaxy_stats(name, 99).await.unwrap();
            }
            assert_eq!(app.save_all().await.unwrap(), 0, "{name}: no-op operations");

            for tick in [COMPLETION, 162] {
                live.get_details(tick, B, None).unwrap();
                app.get_galaxy_details(name, tick, B, None).await.unwrap();
                let galaxies = app.galaxies().lock().await;
                let state = mine_state(&galaxies[name]);
                assert_eq!(state, mine_state(&live), "{name}: continuation at {tick}");
                assert_eq!(
                    (state.1, state.2),
                    (1, vec![]),
                    "{name}: completion at {tick}"
                );
                assert_eq!(galaxies[name].systems()[&B].get_current_tick(), tick);
            }
            assert_eq!(app.save_all().await.unwrap(), 1);
            drop(app);
            db.close().await;

            let db = Database::connect(&url).await.unwrap();
            let completed = db.load_galaxy(name).await.unwrap().unwrap();
            assert_eq!(completed.systems()[&A].get_current_tick(), a_tick);
            assert_eq!(completed.systems()[&B].get_current_tick(), 162);
            assert_eq!(
                mine_state(&completed),
                (mine_state(&live).0, 1, vec![]),
                "{name}: completed state"
            );
            db.close().await;
        }
    }

    #[tokio::test]
    async fn test_persistence_save_all() {
        let app_state = AppState::new_test().await.unwrap();

        // Test manual save (should work even with no galaxies)
        let result = app_state.save_all().await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_app_state_shutdown() {
        let app_state = AppState::new_test().await.unwrap();

        // Test graceful shutdown
        let result = app_state.shutdown().await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_galaxy_preloading() {
        let app_state = AppState::new_test().await.unwrap();
        let config = create_test_config();

        // Create two test galaxies
        app_state
            .create_galaxy("test_galaxy_1", &config, 0)
            .await
            .unwrap();
        app_state
            .create_galaxy("test_galaxy_2", &config, 0)
            .await
            .unwrap();

        // Verify both galaxies are in memory
        {
            let galaxies = app_state.galaxies.lock().await;
            assert!(galaxies.contains_key("test_galaxy_1"));
            assert!(galaxies.contains_key("test_galaxy_2"));
            assert_eq!(galaxies.len(), 2);
        }

        // Test that load_all_galaxies works (should be a no-op since no persistence in test mode)
        let result = app_state.load_all_galaxies().await;
        assert!(result.is_ok());
    }
}
