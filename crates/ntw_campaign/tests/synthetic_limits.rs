//! "No engine limits" (CLAUDE.md, `analysis/modding/MODDING_AUDIT.md` §2): a MADE-UP world far past the
//! original's counts, built in code (no game files, no database), played through the campaign model, our
//! own save format and the real-time battle model.
//!
//! The original: 20 units per army, unit cards scaled to at most their own men. Here: 300 factions, 1,000
//! regions, 40-unit armies and 1,000-man units. The caps are lifted as a mod lifts them, through
//! [`GameLimits`].
//!
//! `BattleSim` itself is a Bevy resource of the game crate; what it advances is
//! [`ntw_sim::battle::model::Battle`], which these tests run.

use std::collections::BTreeMap;
use std::sync::Arc;

use ntw_campaign::own_save::{self, SaveDataRef};
use ntw_campaign::{CampaignInfo, FileKind, PlayerSetup, SaveHeader};
use ntw_sim::battle::fatigue::KvFatigue;
use ntw_sim::battle::model::{Battle, LandUnit};
use ntw_sim::battle::morale::KvMorale;
use ntw_sim::battle::rules::KvRules;
use ntw_sim::battle::shooting::MissileWeapon;
use ntw_sim::calendar::{Calendar, Date, HALF_EARLY};
use ntw_sim::campaign::details::{AttitudeFactor, Relationship, ATTITUDE_FACTORS};
use ntw_sim::campaign::family::{Family, FamilyMember};
use ntw_sim::campaign::pathing::{CellKind, PathGrid};
use ntw_sim::campaign::population::PopulationState;
use ntw_sim::campaign::rules::{BuildingRules, CampaignRules, ForceCaps, UnitRules};
use ntw_sim::campaign::world::Terrain;
use ntw_sim::campaign::{
    BuildingRef, CampaignCommand, CampaignEvent, CampaignModel, CampaignUnit, Character, CharacterId, CharacterKind, CommandError, Faction,
    FactionId, ForceId, GovernmentType, MilitaryForce, Region, RegionId, RegionSlot, Settlement, SlotRef, Stance, UnitId, World,
};
use ntw_sim::fixed::Fixed20;
use ntw_sim::limits::GameLimits;
use ntw_sim::rng::CaRng;

const FACTIONS: u32 = 300;
const REGIONS: u32 = 1000;
const UNITS_PER_ARMY: u32 = 40;
const MEN_PER_UNIT: u32 = 1000;
/// A recruitment queue past the original's 10.
const QUEUE: u32 = 15;
/// Regions per row of the made-up map: [`REGION_SIZE`]-wide squares, all land.
const MAP_COLUMNS: u32 = 40;
const REGION_SIZE: u32 = 4;

const UNIT: &str = "synthetic_unit";
const LEVEL: &str = "test_building_level";
/// A road building one level past the original's top.
const ROAD: &str = "synthetic_road";
/// The human faction and its enemy (neighbours on the map).
const HUMAN: FactionId = FactionId(1);
const ENEMY: FactionId = FactionId(2);

type Pos = (Fixed20, Fixed20);

fn faction_key(f: FactionId) -> String {
    format!("synthetic_faction_{}", f.raw())
}

/// The owner of region `r`: the regions in runs, so every faction holds 3 or 4 neighbouring ones.
fn owner_of(r: u32) -> FactionId {
    FactionId((r * FACTIONS / REGIONS) as i32 + 1)
}

/// The middle of region `r`'s square.
fn centre_of(r: u32) -> Pos {
    let at = |i: u32| Fixed20::from_int((i * REGION_SIZE + REGION_SIZE / 2) as i32);
    (at(r % MAP_COLUMNS), at(r / MAP_COLUMNS))
}

/// `p` moved by whole map units.
fn offset(p: Pos, dx: i32, dz: i32) -> Pos {
    (Fixed20(p.0.0 + Fixed20::from_int(dx).0), Fixed20(p.1.0 + Fixed20::from_int(dz).0))
}

/// A mod's caps: 40 units per army and fleet.
fn limits() -> GameLimits {
    GameLimits { max_land_units: UNITS_PER_ARMY, max_naval_units: vec![UNITS_PER_ARMY], max_recruitment_queue: QUEUE, max_road_level: 4, max_children: 6, ..GameLimits::default() }
}

fn rules() -> CampaignRules {
    let mut rules = CampaignRules::test_rules();
    rules.limits = limits();
    rules.variables.insert("road_level_4_action_point_cost".into(), 0.25);
    let road = BuildingRules { level: 3, ..rules.buildings[LEVEL].clone() };
    rules.buildings.insert(ROAD.into(), road);
    let unit = UnitRules { men: MEN_PER_UNIT, ..rules.units["test_unit"].clone() };
    rules.units.insert(UNIT.into(), unit);
    rules.buildings.get_mut(LEVEL).expect("fixture building").units_allowed.push(UNIT.into());
    for f in 1..=FACTIONS as i32 {
        rules.faction_units.insert(faction_key(FactionId(f)), [UNIT.to_owned()].into_iter().collect());
    }
    rules
}

/// The movement grid: one cell per map unit, all land, every region its own square.
fn terrain() -> Terrain {
    let (w, h) = (MAP_COLUMNS * REGION_SIZE, REGIONS.div_ceil(MAP_COLUMNS) * REGION_SIZE);
    let mut g = PathGrid::new((0.0, 0.0), 1.0, w, h);
    g.kind.fill(CellKind::Land as u8);
    for (i, region) in g.region.iter_mut().enumerate() {
        let (c, r) = (i as u32 % w, i as u32 / w);
        *region = r / REGION_SIZE * MAP_COLUMNS + c / REGION_SIZE;
    }
    g.region_keys = (0..REGIONS).map(|r| format!("synthetic_region_{r}")).collect();
    Terrain(Arc::new(g))
}

fn region(r: u32) -> Region {
    let slot = |i: u32| RegionSlot {
        key: format!("settlement:synthetic_region_{r}:town:test_slot:{i}"),
        slot_type: "test_slot".into(),
        building: (i == 0).then(|| BuildingRef { level_key: LEVEL.into(), health: 100 }),
        position: None,
        port: false,
        holder: None,
        id: 0,
        blockade: None,
    };
    Region {
        id: RegionId(r),
        key: format!("synthetic_region_{r}"),
        owner: owner_of(r),
        settlement: Settlement { key: format!("settlement:synthetic_region_{r}:town"), position: centre_of(r) },
        slots: (0..2).map(slot).collect(),
        road: None,
        fortification: None,
        road_holder: None,
        fortification_holder: None,
        population: 400_000,
        base_gdp: 4000,
        gdp: 4000,
        wealth_growth_offset: 0,
        discontent_growth: 0,
        town_wealth: 1000,
        town_wealth_growth: 0,
        town_wealth_refresh: Default::default(),
        commodity_demand: Vec::new(),
        tax_exempt: false,
        religions: Vec::new(),
        class_bases: Vec::new(),
        unit_resources: Vec::new(),
        population_state: PopulationState { base_capacity: 800_000, trend: 2, ..Default::default() },
        recruitment_queue: Vec::new(),
        construction: Vec::new(),
        garrison: None,
        fleet: None,
        siege: Default::default(),
        traits: Vec::new(),
    }
}

/// The regions sharing a side with region `r`.
fn neighbours(r: u32) -> Vec<RegionId> {
    let c = r % MAP_COLUMNS;
    let near = [(r >= MAP_COLUMNS).then(|| r - MAP_COLUMNS), (c > 0).then(|| r - 1), (c + 1 < MAP_COLUMNS).then_some(r + 1), Some(r + MAP_COLUMNS)];
    near.into_iter().flatten().filter(|&n| n < REGIONS).map(RegionId).collect()
}

fn first_region(f: FactionId) -> u32 {
    (0..REGIONS).find(|&r| owner_of(r) == f).expect("every faction holds a region")
}

/// Adds an army of `units` 1,000-man units led by a general to the world, at `position`.
fn add_army(w: &mut World, id: u32, faction: FactionId, units: u32, position: Pos) {
    let general = CharacterId(id as i32);
    w.characters.insert(
        general,
        Character {
            id: general,
            faction,
            kind: CharacterKind::General,
            position,
            movement_points: 30,
            max_movement_points: 30,
            base_movement_points: 30,
            garrisoned_in: None,
        },
    );
    let unit = |i: u32| CampaignUnit {
        id: UnitId((100_000 + id * 100 + i) as i32),
        unit_key: UNIT.into(),
        men: MEN_PER_UNIT,
        max_men: MEN_PER_UNIT,
        character: (i == 0).then_some(general),
        officer_name: Default::default(),
    };
    w.forces.insert(ForceId(id), MilitaryForce { id: ForceId(id), faction, commander: Some(general), units: (0..units).map(unit).collect(), is_navy: false });
}

/// The army of faction `f`.
fn army_of(f: FactionId) -> ForceId {
    ForceId(10_000 + f.raw() as u32)
}

/// A second army of the human's, half full.
const HALF_ARMY: ForceId = ForceId(20_000);

/// The world: every faction with its regions, a capital and a full army (the human's in two halves), and a
/// diplomacy record for every ordered pair of factions (89,700).
fn synthetic_model() -> CampaignModel {
    let mut w = World::default();
    let factions: Vec<FactionId> = (1..=FACTIONS as i32).map(FactionId).collect();
    for &f in &factions {
        w.factions.insert(
            f,
            Faction {
                id: f,
                key: faction_key(f),
                treasury: 1_000_000,
                government: GovernmentType::AbsoluteMonarchy,
                government_key: String::new(),
                tax_lower: "tax_normal".into(),
                tax_upper: "tax_normal".into(),
                diplomacy: BTreeMap::new(),
            },
        );
        let capital = first_region(f);
        let d = w.faction_details.entry(f).or_default();
        (d.capital, d.capital_2, d.out_of_game) = (Some(RegionId(capital)), Some(RegionId(capital)), Some(false));
        let units = if f == HUMAN { UNITS_PER_ARMY / 2 } else { UNITS_PER_ARMY };
        // On the capital's square, off the settlement.
        add_army(&mut w, army_of(f).raw(), f, units, offset(centre_of(capital), 0, 1));
        for &g in factions.iter().filter(|&&g| g != f) {
            w.relationships.insert((f, g), Relationship { attitudes: vec![AttitudeFactor::default(); ATTITUDE_FACTORS.len()], ..Default::default() });
        }
    }
    add_army(&mut w, HALF_ARMY.raw(), HUMAN, UNITS_PER_ARMY / 2, offset(centre_of(first_region(HUMAN)), 1, 1));
    for r in 0..REGIONS {
        w.regions.insert(RegionId(r), region(r));
        w.region_neighbours.insert(RegionId(r), neighbours(r));
    }
    w.turn_order = factions;
    w.next_id = 10_000_000;

    let start = Date { year: 1805, season: 1, month: 0, half: HALF_EARLY };
    let mut m = CampaignModel::new(Calendar::new(start, 0), CaRng::new(20_111_205), w);
    m.force_caps = ForceCaps::new_campaign(&limits(), None);
    m.rules = Arc::new(rules());
    m.terrain = Some(terrain());
    m.turn.humans = vec![HUMAN];
    m
}

fn men(m: &CampaignModel, f: ForceId) -> u32 {
    m.world.forces.get(&f).map_or(0, |f| f.units.iter().map(|u| u.men).sum())
}

/// Ends the human's turn: a whole round of all 300 factions. Returns how many started their turn.
fn end_round(m: &mut CampaignModel) -> usize {
    let events = m.apply(CampaignCommand::EndTurn).expect("end turn");
    assert_eq!(m.turn.current, Some(HUMAN), "the round comes back to the human");
    events.iter().filter(|e| matches!(e, CampaignEvent::FactionTurnStart { .. })).count()
}

fn info() -> CampaignInfo {
    CampaignInfo {
        kind: FileKind::Save,
        timestamp: 0,
        build_id: "test".into(),
        build_version: "0".into(),
        header: SaveHeader {
            faction_key: faction_key(HUMAN),
            portrait: String::new(),
            turn_number: 1,
            year: 1805,
            season_name: "Spring".into(),
            flag_path: String::new(),
            date: None,
            maps: Vec::new(),
        },
        campaign_key: "synthetic_campaign".into(),
        map_key: "synthetic_map".into(),
        players: (1..=FACTIONS as i32).map(|f| PlayerSetup { faction_key: faction_key(FactionId(f)), is_human: FactionId(f) == HUMAN, is_playable: true }).collect(),
    }
}

/// Prints how long a step took (shown with `--nocapture`).
fn timed<T>(what: &str, f: impl FnOnce() -> T) -> T {
    let start = std::time::Instant::now();
    let out = f();
    eprintln!("synthetic world: {what}: {:.2} s", start.elapsed().as_secs_f32());
    out
}

/// The campaign half: build, orders, whole rounds, a 40-unit autoresolve, save and load.
#[test]
fn a_campaign_far_past_the_originals_counts_plays_and_saves() {
    let mut m = timed("build", synthetic_model);
    assert_eq!((m.world.factions.len(), m.world.regions.len()), (FACTIONS as usize, REGIONS as usize));
    assert_eq!(m.world.relationships.len(), (FACTIONS * (FACTIONS - 1)) as usize);
    assert_eq!((m.max_units(false), m.max_units(true)), (UNITS_PER_ARMY as usize, UNITS_PER_ARMY as usize));
    let mine = army_of(HUMAN);
    let theirs = army_of(ENEMY);

    timed("start", || m.start_campaign());
    assert_eq!(m.turn.current, Some(HUMAN));

    // Two halves of 20 units make one army of 40.
    m.apply(CampaignCommand::MergeForces { force: HALF_ARMY, into: mine }).expect("merge");
    assert!(!m.world.forces.contains_key(&HALF_ARMY), "the half army is used up");
    assert_eq!(m.world.forces[&mine].units.len(), UNITS_PER_ARMY as usize);

    // Recruiting and building in the capital, then whole rounds.
    let home = RegionId(first_region(HUMAN));
    m.apply(CampaignCommand::Recruit { region: home, unit_key: UNIT.into(), target: None }).expect("recruit");
    m.apply(CampaignCommand::ConstructBuilding { region: home, slot: SlotRef::Slot(1), level_key: LEVEL.into() }).expect("construct");
    m.apply(CampaignCommand::DeclareWar { a: HUMAN, b: ENEMY }).expect("war");
    assert_eq!(m.world.factions[&HUMAN].diplomacy.get(&ENEMY), Some(&Stance::War));
    let first_turn = m.calendar.turn_number();
    for _ in 0..2 {
        assert_eq!(timed("round", || end_round(&mut m)), FACTIONS as usize, "every faction gets its turn");
    }
    assert_eq!(m.calendar.turn_number(), first_turn + 2);
    assert_eq!(m.world.factions.len(), FACTIONS as usize);
    assert!(m.world.regions[&home].slots[1].building.is_some(), "the building is finished");
    assert!(m.world.regions[&home].recruitment_queue.is_empty(), "the unit is recruited");

    // The whole 40-unit army walks over the map towards the enemy's and attacks it.
    let to = |m: &CampaignModel, f: ForceId| m.world.characters[&m.world.forces[&f].commander.expect("a commander")].position;
    let (from, target) = (to(&m, mine), to(&m, theirs));
    let step = offset(from, 3, 0);
    m.apply(CampaignCommand::MoveForce { force: mine, to: step }).expect("move");
    assert_eq!(to(&m, mine), step);
    assert_ne!(step, target);
    let events = m.apply(CampaignCommand::AttackForce { force: mine, target: theirs }).expect("attack");
    assert!(events.contains(&CampaignEvent::PreBattle { attacker: mine }), "the attack reaches the enemy: {events:?}");
    let battle = m.pending_battle.clone().expect("a battle waits");
    assert_eq!((battle.attacker, battle.defenders.as_slice()), (mine, [theirs].as_slice()));
    assert_eq!(m.apply(CampaignCommand::EndTurn), Err(CommandError::BattlePending));

    let before = (men(&m, mine), men(&m, theirs));
    assert_eq!(before, (UNITS_PER_ARMY * MEN_PER_UNIT, UNITS_PER_ARMY * MEN_PER_UNIT));

    let events = timed("autoresolve", || m.apply(CampaignCommand::Autoresolve).expect("autoresolve"));
    assert!(matches!(events[0], CampaignEvent::BattleCompleted { attacker, .. } if attacker == mine), "{events:?}");
    let o = m.last_autoresolve.clone().expect("an outcome");
    assert_eq!((o.losses_a.len(), o.losses_b.len()), (UNITS_PER_ARMY as usize, UNITS_PER_ARMY as usize), "every unit fought");
    assert!(o.losses_a.iter().sum::<u32>() > 0 && o.losses_b.iter().sum::<u32>() > 0);

    // Another round after the battle, then the save plays on as the campaign it was made from.
    timed("round", || end_round(&mut m));
    let key = m.world.regions[&home].key.clone();
    m.world.regions.get_mut(&home).expect("home").road = Some(BuildingRef { level_key: ROAD.into(), health: 100 });
    // A family with six children (a mod's limit).
    let mut family = Family { members: vec![FamilyMember::default(); 10], ordinals: Vec::new(), female_heirs: false, more_children: vec![FamilyMember::default(); 2] };
    family.members[0].children = 6;
    family.members[0].set_child_age(5, 41);
    m.world.faction_details.get_mut(&HUMAN).expect("details").family = Some(family);
    // A queue past the original's ten items is full at the mod's limit, and stays so through save and load.
    let order = CampaignCommand::Recruit { region: home, unit_key: UNIT.into(), target: None };
    for _ in 0..QUEUE {
        m.apply(order.clone()).expect("the queue takes it");
    }
    assert_eq!(m.apply(order.clone()), Err(CommandError::NoRecruitmentCapacity));
    let mut loaded = save_and_load(&m);
    let fam = |m: &CampaignModel| m.world.faction_details[&HUMAN].family.clone();
    assert_eq!(fam(&loaded), fam(&m));
    assert_eq!(fam(&loaded).map(|f| (f.more_children.len(), f.members[0].child_age(5))), Some((2, 41)));
    assert_eq!(loaded.world.regions[&home].recruitment_queue.len(), QUEUE as usize);
    assert_eq!(loaded.clone().apply(order), Err(CommandError::NoRecruitmentCapacity));
    assert_eq!((loaded.road_level(&key), loaded.rules.road_cost(4)), (4, 0.25));
    // What a save leaves out by design (`CampaignModel::saved_state_hash`).
    m.script_rngs = Default::default();
    m.world.region_gains.clear();
    assert_eq!(m.state_hash(), loaded.state_hash());
    timed("two rounds side by side", || {
        std::thread::scope(|s| {
            s.spawn(|| end_round(&mut m));
            s.spawn(|| end_round(&mut loaded));
        })
    });
    assert_eq!(m.state_hash(), loaded.state_hash(), "a loaded campaign plays on the same");
}

/// Saves `m` in our own format and loads it back with the same rules and map; checks that the state is equal.
fn save_and_load(m: &CampaignModel) -> CampaignModel {
    let human = faction_key(HUMAN);
    let data = SaveDataRef { human: &human, model: m, rebel_faction: None, script_values: Vec::new(), camera: None };
    let bytes = timed("save", || own_save::write(&info(), &data).expect("save"));
    let (header, back) = timed("load", || own_save::read_parts(&bytes).expect("load"));
    eprintln!("synthetic world: save of {} KB", bytes.len() / 1024);
    assert_eq!(header.players.len(), FACTIONS as usize);
    let mut model = back.model;
    model.rules = m.rules.clone();
    model.terrain = m.terrain.clone();
    assert_eq!(model.state_hash(), m.saved_state_hash());
    assert_eq!(model.world.forces, m.world.forces);
    assert_eq!(model.world.regions, m.world.regions);
    assert_eq!(model.world.relationships, m.world.relationships);
    model
}

/// OBVIOUSLY MADE-UP battle data (round numbers, not game data): morale high enough that the lines hold.
fn battle(units_per_side: u32, men: u32) -> Battle {
    let morale = KvMorale {
        morale_base: 80,
        ums_impetuous_threshold_lower: 90,
        ums_eager_threshold_upper: 95,
        ums_eager_threshold_lower: 70,
        ums_confident_threshold_upper: 75,
        ums_confident_threshold_lower: 50,
        ums_steady_threshold_upper: 55,
        ums_steady_threshold_lower: 30,
        ums_shaken_threshold_upper: 35,
        ums_shaken_threshold_lower: 10,
        ums_wavering_threshold_upper: 15,
        ums_wavering_threshold_lower: -10,
        ums_broken_threshold_upper: -5,
        ums_broken_threshold_lower: -30,
        waver_base_timeout: 20,
        broken_finish_base_timeout: 50,
        ..KvMorale::default()
    };
    let fatigue = KvFatigue {
        idle: -1,
        walking: 1,
        running: 3,
        combat: 4,
        threshold_active: 100,
        threshold_winded: 200,
        threshold_tired: 300,
        threshold_very_tired: 400,
        threshold_exhausted: 500,
        threshold_max: 600,
        ..KvFatigue::default()
    };
    let rules = KvRules {
        armour_melee_piercing_divisor: 2,
        defense_melee_piercing_divisor: 2,
        melee_height_delta_min: -1.0,
        melee_height_delta_max: 1.0,
        relative_melee_height_delta_divisor: 1.0,
        melee_hn_to_xholds_1_max: 0,
        melee_hn_to_xholds_2_max: 10,
        melee_hn_to_xholds_3_max: 20,
        melee_xholds_knockdown_2: 50,
        melee_xholds_knockback_2: 100,
        melee_xholds_stepback_2: 150,
        ..KvRules::default()
    };
    // The mod's unit-size step gives 1,000 men from a 500-man card.
    let mut limits = limits();
    limits.unit_scales.push(2.0);
    let mut b = Battle::with_rules(1805, morale, fatigue, rules);
    assert_eq!(b.set_unit_scale_setting(Some(2.0), &limits), 2.0);
    assert_eq!(b.men_at_scale(men as i32 / 2), men);
    for side in 0..2u8 {
        for k in 0..units_per_side {
            // Two lines facing each other: 1,000 men in 100 files of 10 ranks, 60 m apart.
            let mut u = LandUnit::new(u32::from(side) * 1000 + k, side, b.men_at_scale(men as i32 / 2), (k as f32 * 110.0, f32::from(side) * 60.0));
            u.facing = if side == 0 { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 };
            (u.formation_files, u.formation_width, u.formation_rank_spacing) = (100, 100.0, 1.0);
            (u.melee_attack, u.melee_defence, u.armour) = (8, 4, 4);
            // Half the units shoot, half close in and fight hand to hand.
            if k % 2 == 0 {
                u.missile = Some(MissileWeapon {
                    range: 80,
                    accuracy: 30.0,
                    reload_skill: 50,
                    reload_time_s: 10,
                    damage: 0.5,
                    projectiles_per_shot: 1,
                    is_artillery: false,
                    guns: 0,
                    ballistics: Default::default(),
                });
                u.ammunition = 20;
            }
            b.add_unit(u);
        }
    }
    b
}

/// Fights `units_per_side` a side for `ticks`, twice: the same state both times, with volleys, melee and losses.
fn fight(units_per_side: u32, men: u32, ticks: u32) {
    let run = || {
        let mut b = battle(units_per_side, men);
        let mut volleys = 0;
        for _ in 0..ticks {
            b.step();
            volleys += b.volleys.len();
        }
        (b, volleys)
    };
    let (b, volleys) = timed("battle", run);
    let (again, _) = timed("battle", run);
    assert_eq!(b.state_hash(), again.state_hash(), "deterministic");
    assert_eq!((b.tick, b.units.len()), (ticks, 2 * units_per_side as usize));
    assert!(volleys > 0, "the shooters fire");
    assert!(b.units.iter().any(|u| u.blows_resolved > 0), "the others fight hand to hand");
    let left: u32 = b.units.iter().map(|u| u.men).sum();
    eprintln!("synthetic battle: {volleys} volleys, {left} of {} men left", 2 * units_per_side * men);
    assert!(left < 2 * units_per_side * men, "men fall");
    assert!(b.units.iter().all(|u| u.march.men.len() == men as usize), "every starting man has his own march state");
    assert!(b.units.iter().all(|u| u.max_men == men && u.men <= men));
}

/// The real-time half: two whole 40-unit armies of 1,000-man units (80,000 men) for 30 s of battle.
#[test]
fn a_battle_of_two_forty_unit_armies_runs() {
    fight(UNITS_PER_ARMY, MEN_PER_UNIT, 300);
}
