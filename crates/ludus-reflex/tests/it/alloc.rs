//! Allocazioni per ingresso a regime (nessuno scatto): il ciclo veloce non deve allocare.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use ludus_reflex::{Engine, Outcome};

use crate::support::*;

thread_local!(static ALLOCS: Cell<u64> = const { Cell::new(0) });

/// Conta le allocazioni del thread che prova: le altre prove girano su altri thread.
struct Counting;

// SAFETY: inoltra tutto a `System`; il contatore è un `Cell` per thread senza distruttore.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.with(|n| n.set(n.get() + 1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn count(mut f: impl FnMut() -> Vec<Outcome>) -> u64 {
    let before = ALLOCS.with(Cell::get);
    for _ in 0..100 {
        assert!(f().is_empty());
    }
    ALLOCS.with(Cell::get) - before
}

#[test]
fn steady_inputs_do_not_allocate() {
    let mut e = Engine::new();
    let whens = [
        format!(r#"{{"all":[{{"screen":"a"}},{RED},{{"audio":"c"}}]}}"#),
        r#"{"red_cross":[640,460],"roi":[440,260,400,400],"threshold":0.57}"#.to_string(),
        r#"{"any":[{"event":"goal.failed"},{"screen":"zzz"}]}"#.to_string(),
    ];
    for (i, when) in whens.iter().enumerate() {
        let mut r = rule(when, "");
        r.id = format!("r{i}");
        e.add(r, 0, &mut chirp_sounds).unwrap();
    }
    let (red, block) = (frame(true), vec![0i16; 960]);
    // riscaldamento: la storia del rilevatore e la stringa della schermata prendono la loro capacità
    for t in 0..100 {
        e.on_audio(t, &block);
        e.on_screen(t, Some("a"));
    }
    let got = [
        ("audio", count(|| e.on_audio(200, &block))),
        ("frame", count(|| e.on_frame(200, 16, 9, &red))),
        ("screen", count(|| e.on_screen(200, Some("a")))),
        ("event", count(|| e.on_event(200, "goal.done"))),
    ];
    assert_eq!(got, [("audio", 0), ("frame", 0), ("screen", 0), ("event", 0)], "allocazioni in 100 ingressi");
}
