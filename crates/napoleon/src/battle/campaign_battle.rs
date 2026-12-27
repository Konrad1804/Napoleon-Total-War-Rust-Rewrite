//! A campaign's pending battle as a real-time land battle and back: [`from_pending`] links the
//! battle's units to the campaign's, [`campaign_armies`] gives the armies `build_battle` places
//! and [`collect`] the [`FoughtBattle`] for `CampaignModel::apply_fought_battle`.
//!
//! The human is always battle side 0 (the HUD, camera and AI rely on it).
//!
//! PROVISIONAL (ours, not traced): walled assaults and naval battles stay with the autoresolve;
//! units bring exactly their campaign men (no unit size, or the losses would not map back) and
//! start at full strength (`max_men` = men, as a battle file's units do); all forces of a side
//! deploy as one group in the side's first area; a side uses its first army's technologies; an
//! ambush deploys like any field battle; a draw is not a win for the attacker.

// Not called yet: the campaign does not launch real-time battles.
#![allow(dead_code)]

use bevy::prelude::*;
use ntw_data::GameDatabase;
use ntw_sim::campaign::world::CampaignModel;
use ntw_sim::campaign::{BattleType, FactionId, ForceId, FoughtBattle, UnitId};

use super::BattleSim;
use super::setup::{self, Built, SetupData};

/// The human's battle side.
pub const HUMAN_SIDE: u8 = 0;

/// One battle unit and the campaign unit it stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitLink {
    /// `LandUnit::id` in the battle.
    pub battle_id: u32,
    /// Battle side.
    pub side: u8,
    pub force: ForceId,
    pub unit: UnitId,
}

/// A pending campaign battle as a real-time battle sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignBattle {
    /// The human's faction.
    pub human: FactionId,
    /// True if the human's side ([`HUMAN_SIDE`]) is the campaign's attacker.
    pub human_attacks: bool,
    /// Every unit with men, grouped by force: side 0 first, the human's own forces leading it.
    pub units: Vec<UnitLink>,
}

/// One unit of a [`CampaignArmy`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignArmyUnit {
    pub battle_id: u32,
    /// `units` table key.
    pub key: String,
    /// Men at the start of the battle.
    pub men: u32,
    /// `Some(rank)` if the unit is its army's general.
    pub general_rank: Option<i32>,
}

/// One campaign force in the battle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignArmy {
    pub side: u8,
    /// Faction key.
    pub faction: String,
    /// True for the human's own force.
    pub controllable: bool,
    pub units: Vec<CampaignArmyUnit>,
}

/// Both sides of a campaign battle, for `BattleStart::campaign`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignArmies {
    /// In the order of [`CampaignBattle::units`].
    pub armies: Vec<CampaignArmy>,
    /// Each side's researched technologies, as `BattleStart::technologies`.
    pub technologies: Vec<Option<Vec<String>>>,
}

/// The pending battle for the human to fight. `None` unless it is a land battle of type 0, 1 or 9
/// (field, ambush, unwalled settlement), `human` is on a side and both sides have men.
pub fn from_pending(model: &CampaignModel, human: FactionId) -> Option<CampaignBattle> {
    let pending = model.pending_battle.as_ref()?;
    if !matches!(model.battle_type(pending), BattleType::LandNormal | BattleType::LandAmbush | BattleType::SettlementUnfortified) {
        return None;
    }
    let forces = &model.world.forces;
    let attacker = [pending.attacker];
    let is_human = |f: &ForceId| forces.get(f).is_some_and(|f| f.faction == human);
    let human_attacks = is_human(&pending.attacker);
    if !human_attacks && !pending.defenders.iter().any(is_human) {
        return None;
    }
    if attacker.iter().chain(&pending.defenders).any(|f| forces.get(f).is_none_or(|f| f.is_navy)) {
        return None;
    }
    let sides: [&[ForceId]; 2] =
        if human_attacks { [&attacker, &pending.defenders] } else { [&pending.defenders, &attacker] };
    let mut units = Vec::new();
    let mut next_id = 1;
    for (side, side_forces) in (0u8..).zip(sides) {
        let mut side_forces = side_forces.to_vec();
        side_forces.sort_by_key(|f| !is_human(f));
        for force in side_forces {
            for u in forces[&force].units.iter().filter(|u| u.men > 0) {
                units.push(UnitLink { battle_id: next_id, side, force, unit: u.id });
                next_id += 1;
            }
        }
    }
    let has_men = |side| units.iter().any(|u: &UnitLink| u.side == side);
    (has_men(0) && has_men(1)).then_some(CampaignBattle { human, human_attacks, units })
}

/// Both sides' armies as the campaign has them now (call it for the model `battle` was made from;
/// a unit that is gone is logged and left out).
pub fn campaign_armies(model: &CampaignModel, battle: &CampaignBattle) -> CampaignArmies {
    let mut armies: Vec<CampaignArmy> = Vec::new();
    let mut technologies = vec![None, None];
    for links in battle.units.chunk_by(|a, b| a.force == b.force) {
        let (side, force_id) = (links[0].side, links[0].force);
        let Some(force) = model.world.forces.get(&force_id) else {
            warn!("campaign battle: {force_id:?} is gone; left out");
            continue;
        };
        let faction = model.world.factions.get(&force.faction).map(|f| f.key.clone()).unwrap_or_else(|| {
            warn!("campaign battle: {force_id:?} has no faction");
            String::new()
        });
        if !armies.iter().any(|a| a.side == side) {
            technologies[usize::from(side)] = setup::researched_technologies(model, &faction);
        }
        let units = links
            .iter()
            .filter_map(|link| {
                let Some(u) = force.units.iter().find(|u| u.id == link.unit) else {
                    warn!("campaign battle: {:?} is gone; left out", link.unit);
                    return None;
                };
                let general_rank = model.battle_general_card(force, u).army_general_rank();
                Some(CampaignArmyUnit { battle_id: link.battle_id, key: u.unit_key.clone(), men: u.men, general_rank })
            })
            .collect();
        armies.push(CampaignArmy { side, faction, controllable: force.faction == battle.human, units });
    }
    CampaignArmies { armies, technologies }
}

/// Builds and deploys the armies of a campaign battle (`build_battle`).
pub(super) fn place_armies(db: &GameDatabase, setup: &SetupData, armies: &CampaignArmies, sim: &mut BattleSim) {
    for side_armies in armies.armies.chunk_by(|a, b| a.side == b.side) {
        let Some(first) = side_armies.first() else { continue };
        let side_index = usize::from(first.side);
        sim.side_names[side_index] = db.faction(&first.faction).map_or_else(|| first.faction.clone(), |f| f.screen_name.clone());
        sim.side_factions[side_index] = first.faction.clone();
        let mut built = Vec::new();
        for (ri, army) in side_armies.iter().enumerate() {
            for cu in &army.units {
                let Some(key) = setup::resolve_spec_key(db, &cu.key) else {
                    warn!("campaign battle: unit {} is not a land unit in the database; it sits the battle out", cu.key);
                    continue;
                };
                let (mut unit, mut info) = setup::unit_of_men(db, setup, &key, cu.battle_id, army.side, Some(cu.men));
                unit.general_rank = cu.general_rank;
                if cu.general_rank.is_some() {
                    info.general = Some(info.name.clone());
                }
                unit.army_index = setup::army_number(ri);
                info.faction = army.faction.clone();
                info.controllable = army.controllable;
                info.army = (side_index, ri);
                built.push(Built { unit, info });
            }
        }
        let area = setup.deployment.as_ref().and_then(|d| d.alliances.get(side_index)).and_then(|a| a.areas.first());
        if first.side == HUMAN_SIDE {
            sim.deployment_area = area.cloned();
        }
        setup::deploy_army(db, setup, side_index, area, &first.faction, &mut built);
        for b in built {
            sim.add_unit(b.unit, b.info);
        }
    }
}

/// The result of the fought battle: each campaign unit's living men (routed units and units that
/// left the field keep theirs; a unit that was not in the battle is not listed, so it keeps its
/// men). `winner` is the winning battle side, `None` for a draw.
pub fn collect(sim: &BattleSim, battle: &CampaignBattle, winner: Option<u8>) -> FoughtBattle {
    FoughtBattle {
        attacker_won: winner.is_some_and(|side| (side == HUMAN_SIDE) == battle.human_attacks),
        survivors: battle.units.iter().filter_map(|l| Some((l.unit, sim.unit(l.battle_id)?.men))).collect(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::battle::setup::{FIRST_SEED, build_battle};
    use ntw_sim::calendar::{Calendar, Date, HALF_EARLY};
    use ntw_sim::campaign::CampaignRules;
    use ntw_sim::campaign::PendingBattle;
    use ntw_sim::campaign::world::{
        BuildingRef, Character, CharacterKind, Faction, GovernmentType, MilitaryForce, Region, Settlement, World,
        CampaignUnit,
    };
    use ntw_sim::campaign::{CharacterId, RegionId};
    use ntw_sim::fixed::Fixed20;
    use ntw_sim::rng::CaRng;

    const A: FactionId = FactionId(1);
    const B: FactionId = FactionId(2);
    const C: FactionId = FactionId(3);

    /// A (force 10: a general's unit at 60 men and a second unit) attacks B's forces 20 and 21.
    fn model() -> CampaignModel {
        let mut w = World::default();
        for (id, key) in [(A, "a"), (B, "b"), (C, "c")] {
            let faction = Faction {
                id,
                key: key.into(),
                treasury: 0,
                government: GovernmentType::Republic,
                government_key: String::new(),
                tax_lower: String::new(),
                tax_upper: String::new(),
                diplomacy: Default::default(),
            };
            w.factions.insert(id, faction);
        }
        let zero = (Fixed20::from_int(0), Fixed20::from_int(0));
        let general = Character {
            id: CharacterId(100),
            faction: A,
            kind: CharacterKind::General,
            position: zero,
            movement_points: 0,
            max_movement_points: 0,
            base_movement_points: 0,
            garrisoned_in: None,
        };
        w.characters.insert(general.id, general);
        let unit = |id, men, character| CampaignUnit {
            id: UnitId(id),
            unit_key: "fixture_line_infantry".into(),
            men,
            max_men: 100,
            character,
            officer_name: Default::default(),
        };
        for (id, faction, commander, units) in [
            (10, A, Some(CharacterId(100)), vec![unit(1, 60, Some(CharacterId(100))), unit(2, 100, None)]),
            (20, B, None, vec![unit(3, 80, None)]),
            (21, B, None, vec![unit(4, 70, None), unit(5, 90, None)]),
        ] {
            w.forces.insert(ForceId(id), MilitaryForce { id: ForceId(id), faction, commander, units, is_navy: false });
        }
        let start = Date { year: 1805, season: 1, month: 0, half: HALF_EARLY };
        let mut m = CampaignModel::new(Calendar::new(start, 0), CaRng::new(1), w);
        m.rules = Arc::new(CampaignRules::test_rules());
        m.pending_battle = Some(PendingBattle {
            attacker: ForceId(10),
            defenders: vec![ForceId(20), ForceId(21)],
            settlement: None,
            resume: None,
            ambush: false,
        });
        m
    }

    fn fight(m: &CampaignModel, battle: &CampaignBattle) -> BattleSim {
        let armies = campaign_armies(m, battle);
        let technologies = armies.technologies.clone();
        // A unit size is set, and must not thin the campaign's men.
        let setup = SetupData { campaign: Some(armies), technologies, unit_size: Some(0.5), ..Default::default() };
        build_battle(&GameDatabase::test_fixture(), &setup, FIRST_SEED)
    }

    /// (side, men, max men, army index, controllable) of every unit in id order.
    fn placed(sim: &BattleSim) -> Vec<(u8, u32, u32, u32, bool)> {
        sim.units_with_info().map(|(u, i)| (u.side, u.men, u.max_men, u.army_index, i.controllable)).collect()
    }

    #[test]
    fn the_human_attacker_is_side_0() {
        let m = model();
        let battle = from_pending(&m, A).unwrap();
        assert!(battle.human_attacks);
        let sim = fight(&m, &battle);
        assert_eq!(
            placed(&sim),
            [(0, 60, 60, 0, true), (0, 100, 100, 0, true), (1, 80, 80, 0, false), (1, 70, 70, 1, false), (1, 90, 90, 1, false)]
        );
        assert_eq!(sim.side_factions, ["a".to_string(), "b".to_string()]);
        assert!(sim.battle.units[0].general_rank.is_some());
        assert!(sim.battle.units[1..].iter().all(|u| u.general_rank.is_none()));
    }

    #[test]
    fn the_human_defender_is_side_0_with_both_forces() {
        let m = model();
        let battle = from_pending(&m, B).unwrap();
        assert!(!battle.human_attacks);
        let links: Vec<_> = battle.units.iter().map(|l| (l.side, l.force.0, l.unit.0)).collect();
        assert_eq!(links, [(0, 20, 3), (0, 21, 4), (0, 21, 5), (1, 10, 1), (1, 10, 2)]);
        let sim = fight(&m, &battle);
        assert_eq!(
            placed(&sim),
            [(0, 80, 80, 0, true), (0, 70, 70, 1, true), (0, 90, 90, 1, true), (1, 60, 60, 0, false), (1, 100, 100, 0, false)]
        );
        assert_eq!(sim.side_factions, ["b".to_string(), "a".to_string()]);
    }

    /// An ally listed first among the defenders: the human's own force still leads side 0.
    #[test]
    fn the_humans_force_leads_an_allied_side() {
        let mut m = model();
        m.world.forces.get_mut(&ForceId(20)).unwrap().faction = C;
        let battle = from_pending(&m, B).unwrap();
        let sim = fight(&m, &battle);
        let control: Vec<_> = placed(&sim).iter().map(|p| (p.0, p.3, p.4)).collect();
        assert_eq!(control, [(0, 0, true), (0, 0, true), (0, 1, false), (1, 0, false), (1, 0, false)]);
        assert_eq!(sim.side_factions[0], "b");
    }

    #[test]
    fn no_fight_loses_nobody() {
        let mut m = model();
        let before = m.world.forces.clone();
        let battle = from_pending(&m, A).unwrap();
        let result = collect(&fight(&m, &battle), &battle, Some(0));
        assert_eq!(result.survivors, [(1, 60), (2, 100), (3, 80), (4, 70), (5, 90)].map(|(u, n)| (UnitId(u), n)));
        m.apply_fought_battle(result).unwrap();
        for (id, f) in before {
            assert_eq!(m.world.forces[&id].units, f.units, "{id:?}");
        }
    }

    #[test]
    fn routed_and_departed_units_keep_their_living_men() {
        let m = model();
        let battle = from_pending(&m, B).unwrap();
        let mut sim = fight(&m, &battle);
        sim.battle.units[0].men = 33;
        sim.battle.units[1].left_field = true;
        sim.battle.units[1].active = false;
        sim.battle.units[2].morale.state = ntw_sim::battle::morale::MoraleState::Shattered;
        sim.battle.units[3].men = 0;
        let result = collect(&sim, &battle, None);
        assert_eq!(result.survivors, [(3, 33), (4, 70), (5, 90), (1, 0), (2, 100)].map(|(u, n)| (UnitId(u), n)));
        assert!(!result.attacker_won, "a draw");
    }

    #[test]
    fn the_winning_side_becomes_the_attacker_or_the_defender() {
        let m = model();
        for (human, side, attacker_won) in [(A, 0, true), (A, 1, false), (B, 0, false), (B, 1, true)] {
            let battle = from_pending(&m, human).unwrap();
            assert_eq!(collect(&fight(&m, &battle), &battle, Some(side)).attacker_won, attacker_won, "{human:?} side {side}");
        }
    }

    #[test]
    fn what_is_not_fought_in_real_time() {
        assert!(from_pending(&model(), C).is_none(), "no human on a side");
        let mut m = model();
        m.pending_battle = None;
        assert!(from_pending(&m, A).is_none(), "nothing pending");
        let mut m = model();
        for f in m.world.forces.values_mut() {
            f.is_navy = true;
        }
        assert!(from_pending(&m, A).is_none(), "naval");
        for side in [vec![10], vec![20, 21]] {
            let mut m = model();
            for f in &side {
                m.world.forces.get_mut(&ForceId(*f)).unwrap().units.iter_mut().for_each(|u| u.men = 0);
            }
            assert!(from_pending(&m, A).is_none(), "no men in {side:?}");
        }
        // A settlement: unwalled is fought (type 9), walled is not (type 6).
        let mut m = model();
        m.pending_battle.as_mut().unwrap().settlement = Some(RegionId(1));
        m.world.regions.insert(RegionId(1), region());
        assert!(from_pending(&m, A).is_some());
        m.world.regions.get_mut(&RegionId(1)).unwrap().fortification = Some(BuildingRef { level_key: "wall".into(), health: 100 });
        assert!(from_pending(&m, A).is_none(), "walled");
    }

    fn region() -> Region {
        Region {
            id: RegionId(1),
            key: "r".into(),
            owner: B,
            settlement: Settlement { key: "s".into(), position: (Fixed20::from_int(0), Fixed20::from_int(0)) },
            slots: Vec::new(),
            road: None,
            fortification: None,
            road_holder: None,
            fortification_holder: None,
            population: 0,
            base_gdp: 0,
            gdp: 0,
            wealth_growth_offset: 0,
            discontent_growth: 0,
            town_wealth: 0,
            town_wealth_growth: 0,
            town_wealth_refresh: Default::default(),
            commodity_demand: Vec::new(),
            tax_exempt: false,
            religions: Vec::new(),
            class_bases: Vec::new(),
            unit_resources: Vec::new(),
            population_state: Default::default(),
            recruitment_queue: Vec::new(),
            construction: Vec::new(),
            garrison: None,
            fleet: None,
            siege: Default::default(),
            traits: Vec::new(),
        }
    }
}
