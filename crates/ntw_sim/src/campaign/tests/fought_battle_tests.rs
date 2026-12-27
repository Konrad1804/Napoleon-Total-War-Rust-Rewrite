//! Applying a fought land battle's per-unit result ([`CampaignModel::apply_fought_battle`]).

use super::*;
use crate::campaign::FoughtBattle;

const ATTACKER: ForceId = ForceId(1000);
const DEFENDER: ForceId = ForceId(1001);

/// A's one unit (80 men) has attacked B's two (80 each).
fn attacked() -> CampaignModel {
    let mut m = test_model();
    m.world.characters.get_mut(&CharacterId(101)).unwrap().position = pos(5, 0);
    m.apply(CampaignCommand::DeclareWar { a: A, b: B }).unwrap();
    m.apply(CampaignCommand::AttackForce { force: ATTACKER, target: DEFENDER }).unwrap();
    assert!(m.pending_battle.is_some());
    m
}

fn fought(attacker_won: bool, survivors: &[(i32, u32)]) -> FoughtBattle {
    FoughtBattle { attacker_won, survivors: survivors.iter().map(|&(u, men)| (UnitId(u), men)).collect() }
}

fn men(m: &CampaignModel, force: ForceId) -> Vec<(i32, u32)> {
    m.world.forces.get(&force).map(|f| f.units.iter().map(|u| (u.id.0, u.men)).collect()).unwrap_or_default()
}

#[test]
fn the_exact_men_come_back_and_the_campaign_rng_is_not_drawn() {
    let mut m = attacked();
    let rng = m.rng;
    // Unit 3 is not listed; unit 2 claims more men than it had; unit 99 is in no battle.
    let ev = m.apply_fought_battle(fought(true, &[(1, 37), (2, 500), (99, 1)])).unwrap();
    assert_eq!(men(&m, ATTACKER), [(1, 37)]);
    assert_eq!(men(&m, DEFENDER), [(2, 80), (3, 80)]);
    assert_eq!(m.rng, rng);
    assert!(m.pending_battle.is_none());
    assert!(matches!(ev[0], CampaignEvent::BattleCompleted { attacker: ATTACKER, attacker_won: true, .. }));
}

/// The same men and winner as an autoresolve give the same events and the same world, a wiped-out unit
/// and its character included.
#[test]
fn it_settles_as_the_autoresolve_does() {
    let mut start = attacked();
    // B's colonel rides with a unit that is below the minimum strength before any loss: it is removed
    // and he falls, however the battle is settled.
    let f = start.world.forces.get_mut(&DEFENDER).unwrap();
    f.units[0].men = 1;
    f.units[0].character = Some(CharacterId(101));
    let mut auto = start.clone();
    let auto_events = auto.apply(CampaignCommand::Autoresolve).unwrap();
    let o = auto.last_autoresolve.clone().unwrap();
    let survivors: Vec<(i32, u32)> = men(&start, ATTACKER)
        .into_iter()
        .zip(&o.losses_a)
        .chain(men(&start, DEFENDER).into_iter().zip(&o.losses_b))
        .map(|((id, before), lost)| (id, before.saturating_sub(*lost)))
        .collect();

    let mut played = start.clone();
    let events = played.apply_fought_battle(fought(o.a_won, &survivors)).unwrap();
    assert_eq!(events, auto_events);
    assert_eq!(played.world, auto.world);
    assert_eq!(played.rng, start.rng);
    assert!(!played.world.characters.contains_key(&CharacterId(101)));
    assert!(men(&played, DEFENDER).iter().all(|&(id, _)| id != 2));
}

#[test]
fn a_wiped_out_army_is_destroyed_with_its_general() {
    let mut m = attacked();
    let ev = m.apply_fought_battle(fought(false, &[(1, 0)])).unwrap();
    assert!(ev.contains(&CampaignEvent::ForceDestroyed { force: ATTACKER }));
    assert!(!m.world.forces.contains_key(&ATTACKER));
    assert!(!m.world.characters.contains_key(&CharacterId(100)));
}

#[test]
fn a_won_assault_on_an_unwalled_settlement_captures_it() {
    let mut m = attacked();
    m.pending_battle.as_mut().unwrap().settlement = Some(RegionId(11));
    assert!(m.world.regions[&RegionId(11)].fortification.is_none());
    let ev = m.apply_fought_battle(fought(true, &[(2, 0), (3, 20)])).unwrap();
    assert!(ev.contains(&CampaignEvent::SettlementOccupied { region: RegionId(11), faction: A }));
    assert_eq!(m.world.regions[&RegionId(11)].owner, A);
    assert!(!m.world.forces.contains_key(&DEFENDER));
}

#[test]
fn without_a_land_battle_pending_it_is_refused_and_changes_nothing() {
    let mut m = test_model();
    let before = m.state_hash();
    assert_eq!(m.apply_fought_battle(fought(true, &[(1, 0)])), Err(CommandError::NoPendingBattle));
    assert_eq!(m.state_hash(), before);
    let mut m = attacked();
    m.world.forces.get_mut(&ATTACKER).unwrap().is_navy = true;
    let before = m.state_hash();
    assert!(matches!(m.apply_fought_battle(fought(true, &[(1, 0)])), Err(CommandError::Unsupported(_))));
    assert_eq!(m.state_hash(), before);
}

/// A "won" battle that left the attacker no army (no men, or fewer than the minimum strength).
#[test]
fn a_destroyed_attacker_takes_no_settlement() {
    for left in [0, 1] {
        let mut m = attacked();
        m.pending_battle.as_mut().unwrap().settlement = Some(RegionId(11));
        let ev = m.apply_fought_battle(fought(true, &[(1, left)])).unwrap();
        assert!(!m.world.forces.contains_key(&ATTACKER));
        assert_eq!(m.world.regions[&RegionId(11)].owner, B);
        assert!(m.world.forces.contains_key(&DEFENDER));
        assert!(m.pending_capture.is_none());
        assert!(!ev.iter().any(|e| matches!(e, CampaignEvent::SettlementOccupied { .. })));
    }
}
