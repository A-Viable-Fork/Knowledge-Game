// D5: a killed claim is shown in every view, dimmed. Dimming lowers its halo only; its core keeps
// its own shape and full strength, and its text keeps the state colour at full alpha.
use atlas_core::state::ClaimState;
use atlas_theme::{Registry, StarInput, marks};

const KILLED: StarInput = StarInput { state: ClaimState::Killed, held: false };
const READ: StarInput = StarInput { state: ClaimState::Read, held: false };

#[test]
fn a_killed_halo_is_dimmed_and_its_core_is_not() {
    for t in Registry::builtin().themes() {
        for &(r, tw) in &[(2.0, 1.0), (6.0, 0.8), (16.0, 1.0)] {
            let (h, c) = (marks::halo(t, KILLED, r, tw, true), marks::core(t, KILLED, r, tw, true));
            let full = t.marks.halo_alpha * tw;
            assert!((h.alpha - full * marks::KILLED_HALO_DIM).abs() < 1e-6, "{}: killed halo {} not dimmed from {full}", t.name, h.alpha);
            assert!(h.alpha < marks::halo(t, READ, r, tw, true).alpha, "{}: a killed halo must be dimmer than a read one", t.name);
            assert_eq!(c.alpha, marks::core(t, READ, r, tw, true).alpha, "{}: a killed core keeps full strength", t.name);
            assert_eq!((c.px, h.px), (marks::core(t, READ, r, tw, true).px, marks::halo(t, READ, r, tw, true).px), "{}: dimming never changes size", t.name);
        }
    }
}

#[test]
fn a_dimmed_killed_claim_keeps_its_own_shape() {
    for t in Registry::builtin().themes() {
        let killed = t.star(KILLED).shape;
        for s in ClaimState::ALL.into_iter().filter(|s| *s != ClaimState::Killed) {
            assert_ne!(killed, t.star(StarInput { state: s, held: false }).shape, "{}: killed is drawn like {}", t.name, s.name());
        }
    }
}

#[test]
fn a_killed_claims_text_is_not_dimmed() {
    // the app and the contrast check both colour a shown claim's text with its state colour at
    // alpha 1; dimming lives only in `marks`, so this pins that the state keeps a colour of its own
    for t in Registry::builtin().themes() {
        assert_eq!(t.star(KILLED).color, t.states.killed.color, "{}", t.name);
    }
    assert_eq!(marks::state_dim(ClaimState::Killed).1, 1.0);
}
