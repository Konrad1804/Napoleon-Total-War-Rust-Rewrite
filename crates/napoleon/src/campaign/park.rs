//! The campaign while a battle is fought: leaving the map for [`GameMode::Battle`] parks the running
//! campaign whole (model, Lua state, RNGs, camera), and coming back shows it again without loading or
//! starting anything (`scene::enter`). Leaving for any other mode drops it.
//!
//! To fight a battle from the campaign: insert `battle::BattleStart`, load the map
//! (`terrain::load_battle_map`) and set `NextState` to `GameMode::Battle`. Every way out of that
//! battle leads back to the campaign ([`return_to_campaign`]). Between the two, whatever settles the
//! battle finds the model in [`ParkedCampaign::sim`].

use std::time::Instant;

use bevy::prelude::*;
use bevy::state::state::{ExitSchedules, StateTransitionSystems};
use bevy::state::state_scoped::despawn_entities_on_exit_state;

use super::camera::{CameraBookmarks, CampaignCamera};
use super::play::{CampaignSim, CharacterMarker};
use super::scene::CampaignGround;
use crate::GameMode;
use crate::battle::{BattleSim, BattleStart};
use crate::frontend::AutoScreenshot;

/// The campaign a battle is fought for. Non-`Send` (it owns the Lua state).
pub struct ParkedCampaign {
    /// The running campaign, as it was left.
    pub sim: CampaignSim,
    /// Its map's display data, so coming back does not read the map again.
    pub(super) ground: CampaignGround,
    pub(super) camera: CampaignCamera,
    pub(super) bookmarks: CameraBookmarks,
}

/// Registers the way back from a battle and the harness.
pub(super) fn plugin(app: &mut App) {
    // The camera must still exist when the campaign is parked (Bevy leaves the order open).
    app.configure_sets(StateTransition, ExitSchedules::<GameMode>::default().before(despawn_entities_on_exit_state::<GameMode>))
        .add_systems(OnExit(GameMode::Battle), reset_after_battle)
        .add_systems(StateTransition, return_to_campaign.before(StateTransitionSystems::DependentTransitions).run_if(in_state(GameMode::Battle)))
        .add_systems(
            Update,
            (test_battle.run_if(in_state(GameMode::Battle)), test_campaign.run_if(in_state(GameMode::Campaign))).run_if(resource_exists::<ParkTest>),
        );
}

/// Takes the running campaign out of the world on leaving its mode: parked when a battle comes next,
/// else dropped.
pub(super) fn park_or_drop(world: &mut World) {
    let sim = world.remove_non_send::<CampaignSim>();
    let ground = world.remove_resource::<CampaignGround>();
    // `State` holds the mode being entered while `OnExit` runs.
    if *world.resource::<State<GameMode>>().get() != GameMode::Battle {
        return;
    }
    let camera = world.query::<(&CampaignCamera, &CameraBookmarks)>().single(world).map(|(c, b)| (*c, b.clone()));
    let (Some(mut sim), Some(ground), Ok((camera, bookmarks))) = (sim, ground, camera) else {
        warn!("Campaign: not running, so nothing is kept over the battle");
        return;
    };
    // The displays' `Local` stamps outlive the mode: a new generation makes them draw again.
    sim.generation += 1;
    world.insert_non_send(ParkedCampaign { sim, ground, camera, bookmarks });
}

/// The battle's screens leave for the front end; with a campaign parked they lead back to it instead.
fn return_to_campaign(parked: Option<NonSend<ParkedCampaign>>, mut next: ResMut<NextState<GameMode>>) {
    if parked.is_some() && matches!(*next, NextState::Pending(GameMode::FrontEnd)) {
        info!("Battle: back to the campaign");
        next.set(GameMode::Campaign);
    }
}

/// Clears what a battle leaves behind: its pause or speed on the virtual clock (which the campaign's
/// walks run on) and its [`BattleStart`], which the next battle would fight again.
fn reset_after_battle(mut commands: Commands, mut time: ResMut<Time<Virtual>>) {
    time.unpause();
    time.set_relative_speed(1.0);
    commands.remove_resource::<BattleStart>();
}

/// The harness step `parktest` (`--campaign-ui-click ...,parktest,...`): what the campaign was before
/// the staged battle, compared once it is back.
#[derive(Resource)]
pub(super) struct ParkTest {
    before: Seen,
    /// The last frame of the mode being left.
    left: Instant,
    /// Frames and real seconds in the battle.
    battle: (u32, f32),
    /// The same in the campaign after it.
    campaign: (u32, f32),
}

/// What [`ParkTest`] compares.
#[derive(Debug, PartialEq)]
struct Seen {
    state_hash: u64,
    camera: Option<(Vec2, f32)>,
    markers: usize,
    /// Everything drawn in 3D, so a scene left over from the battle shows.
    meshes: usize,
}

fn look(world: &mut World) -> Seen {
    let state_hash = world.non_send::<CampaignSim>().model().state_hash();
    Seen {
        state_hash,
        camera: world.query::<&CampaignCamera>().single(world).ok().map(|c| (c.target, c.distance)),
        markers: world.query::<&CharacterMarker>().iter(world).count(),
        meshes: world.query::<&Mesh3d>().iter(world).count(),
    }
}

/// Starts [`ParkTest`]: the battle harness's test armies on its default map.
pub(super) fn start_test(world: &mut World) {
    let before = look(world);
    info!("Park test: before {before:x?}");
    let t = Instant::now();
    crate::terrain::load_battle_map(world, crate::terrain::DEFAULT_MAP);
    info!("Park test: battle map read in {:.0} ms", t.elapsed().as_secs_f32() * 1000.0);
    world.insert_resource(ParkTest { before, left: Instant::now(), battle: (0, 0.0), campaign: (0, 0.0) });
    world.resource_mut::<NextState<GameMode>>().set(GameMode::Battle);
}

/// The frame of a mode whose start counts as "the mode is up" (the first ones still upload).
const UP_FRAME: u32 = 3;

/// Decides the test battle after 2 s, paused (so the clock's reset shows), and leaves it 2 s later as
/// the results screen does. With `--battle-ui-click` those clicks end the battle instead.
fn test_battle(
    mut test: ResMut<ParkTest>,
    mut sim: ResMut<BattleSim>,
    mut next: ResMut<NextState<GameMode>>,
    time: Res<Time<Real>>,
    shot: Option<ResMut<AutoScreenshot>>,
) {
    if let Some(mut shot) = shot {
        shot.secs = 0.0;
    }
    test.battle.0 += 1;
    if test.battle.0 <= UP_FRAME {
        if test.battle.0 == UP_FRAME {
            info!("Park test: campaign -> battle in {:.0} ms", test.left.elapsed().as_secs_f32() * 1000.0);
        }
        return;
    }
    test.left = Instant::now();
    if std::env::args().any(|a| a == "--battle-ui-click") {
        return;
    }
    test.battle.1 += time.delta_secs();
    if test.battle.1 >= 2.0 && sim.phase() != crate::battle::BattlePhase::Finished {
        sim.finish(ntw_sim::battle::victory::Outcome::Won { side: 0 });
        sim.set_speed(ntw_sim::battle::speed::BattleSpeed::Paused);
    }
    if test.battle.1 >= 4.0 {
        next.set(GameMode::FrontEnd);
    }
}

/// Compares the campaign that came back with the one that left, once it has settled for 2 s.
fn test_campaign(world: &mut World) {
    let dt = world.resource::<Time<Real>>().delta_secs();
    let mut test = world.resource_mut::<ParkTest>();
    if test.battle.0 == 0 {
        return;
    }
    test.campaign.0 += 1;
    test.campaign.1 += dt;
    if test.campaign.0 == UP_FRAME {
        info!("Park test: battle -> campaign in {:.0} ms", test.left.elapsed().as_secs_f32() * 1000.0);
        test.campaign.1 = 0.0;
    }
    if test.campaign.0 <= UP_FRAME || test.campaign.1 < 2.0 {
        return;
    }
    let test = world.remove_resource::<ParkTest>().expect("the run condition");
    let after = look(world);
    let clock = world.resource::<Time<Virtual>>();
    let clock_reset = !clock.is_paused() && clock.relative_speed() == 1.0;
    if after == test.before && clock_reset {
        info!("Park test: passed, after {after:x?}");
    } else {
        error!("Park test: FAILED, before {:x?}, after {after:x?}, clock reset: {clock_reset}", test.before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::state::app::StatesPlugin;
    use ntw_script::{ScriptHost, ScriptSource};
    use std::rc::Rc;
    use std::sync::Arc;

    /// The modes and the parking alone: no scene, no window.
    fn app(mode: GameMode) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin)).insert_state(mode).add_plugins(plugin).add_systems(OnExit(GameMode::Campaign), park_or_drop);
        app.update();
        app
    }

    fn go(app: &mut App, mode: GameMode) {
        app.world_mut().resource_mut::<NextState<GameMode>>().set(mode);
        app.update();
    }

    fn mode(app: &App) -> GameMode {
        *app.world().resource::<State<GameMode>>().get()
    }

    /// Bug: a battle left paused or at x4 kept that clock, on which the campaign's walks run, and its
    /// armies stayed set for the next battle.
    #[test]
    fn a_battles_clock_and_armies_end_with_it() {
        let mut app = app(GameMode::Battle);
        let mut time = app.world_mut().resource_mut::<Time<Virtual>>();
        time.pause();
        time.set_relative_speed(4.0);
        app.insert_resource(BattleStart { key: "k".into(), spec: None, map: None, technologies: Vec::new(), custom: Vec::new(), campaign: None });
        go(&mut app, GameMode::FrontEnd);
        let time = app.world().resource::<Time<Virtual>>();
        assert!(!time.is_paused());
        assert_eq!(time.relative_speed(), 1.0);
        assert!(!app.world().contains_resource::<BattleStart>());
    }

    #[test]
    fn a_battle_without_a_campaign_leaves_for_the_front_end() {
        let mut app = app(GameMode::Battle);
        go(&mut app, GameMode::FrontEnd);
        assert_eq!(mode(&app), GameMode::FrontEnd);
    }

    /// The start position as a running campaign (without scripts), its camera moved. `None` without
    /// the install.
    fn campaign(app: &mut App) -> Option<u64> {
        let dir = crate::config::game_data_dir();
        let db = ntw_data::GameDatabase::from_install(&dir).ok()?;
        let vfs = ntw_formats::pack::Vfs::open_install(&dir).ok()?;
        let files = ntw_formats::pack::GameFiles { vfs: &vfs };
        let opened = ntw_campaign::source::open(files, ntw_campaign::source::Start::New("eur_napoleon", None), &db).unwrap();
        let (loaded, map) = (opened.loaded, opened.map.display);
        let host = ScriptHost::new(loaded.model, "france", ScriptSource::empty()).unwrap();
        let hash = host.model().state_hash();
        let saver = super::super::play::CampaignSaver {
            script: host.handle(),
            campaign: "eur_napoleon".into(),
            human: "france".into(),
            info: loaded.info,
            rebel_faction: loaded.rebel_faction,
            pictures: Arc::new(Vec::new()),
            camera: std::cell::Cell::new(ntw_campaign::camera::CameraView::looking_at(0.0, 0.0, 0.5)),
            named_cameras: Vec::new(),
        };
        let world = app.world_mut();
        world.insert_non_send(CampaignSim {
            host,
            saver: Rc::new(saver),
            session: CampaignSim::new_session(),
            generation: 7,
            selected: None,
            selected_region: None,
            selected_fort: None,
            moves: Default::default(),
            outcome_movies: Vec::new(),
            campaign_lost: Vec::new(),
            last_message: String::new(),
            demo_target: None,
        });
        world.insert_resource(CampaignGround(map));
        let camera = CampaignCamera { target: Vec2::new(12.0, -34.0), distance: 40.0, min: Vec2::splat(-99.0), max: Vec2::splat(99.0), ground: 1.0 };
        world.spawn((camera, DespawnOnExit(GameMode::Campaign)));
        Some(hash)
    }

    /// A battle parks the campaign as it is, camera included, and every exit from it comes back;
    /// leaving for the menu, or loading a save (the campaign entered again), drops it.
    #[test]
    fn only_a_battle_parks_the_campaign() {
        let mut app = app(GameMode::Campaign);
        let Some(hash) = campaign(&mut app) else {
            eprintln!("skipped: no install");
            return;
        };
        go(&mut app, GameMode::Battle);
        let parked = app.world().non_send::<ParkedCampaign>();
        assert_eq!(parked.sim.model().state_hash(), hash);
        assert_eq!(parked.sim.generation, 8, "displays draw it again");
        assert_eq!((parked.camera.target, parked.camera.distance), (Vec2::new(12.0, -34.0), 40.0));
        assert!(app.world().get_non_send::<CampaignSim>().is_none());
        go(&mut app, GameMode::FrontEnd);
        assert_eq!(mode(&app), GameMode::Campaign, "the battle's exit comes back");
        // `scene::enter` takes it out of the park.
        for next in [GameMode::Campaign, GameMode::FrontEnd] {
            if let Some(parked) = app.world_mut().remove_non_send::<ParkedCampaign>() {
                app.world_mut().insert_non_send(parked.sim);
            } else {
                go(&mut app, GameMode::Campaign);
                campaign(&mut app);
            }
            go(&mut app, next);
            assert!(app.world().get_non_send::<ParkedCampaign>().is_none(), "left for {next:?}");
            assert!(app.world().get_non_send::<CampaignSim>().is_none(), "left for {next:?}");
        }
    }
}
