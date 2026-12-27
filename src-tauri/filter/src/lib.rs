//! Rauschunterdrueckung fuers Mithoeren als LADSPA-Plugin, damit PipeWire sie direkt im Tonweg rechnet.
//! Die Schnittstelle ist klein genug, um sie hier von Hand aufzuschreiben (ladspa.h, Version 1.1).

pub mod dsp;

use dsp::Denoiser;
use std::ffi::{c_char, c_int, c_ulong, c_void};
use std::ptr::{null, null_mut};

type Handle = *mut c_void;

#[repr(C)]
struct RangeHint {
    hint: c_int,
    low: f32,
    high: f32,
}

#[repr(C)]
pub struct Descriptor {
    unique_id: c_ulong,
    label: *const c_char,
    properties: c_int,
    name: *const c_char,
    maker: *const c_char,
    copyright: *const c_char,
    port_count: c_ulong,
    port_descriptors: *const c_int,
    port_names: *const *const c_char,
    port_range_hints: *const RangeHint,
    implementation_data: *mut c_void,
    instantiate: Option<unsafe extern "C" fn(*const Descriptor, c_ulong) -> Handle>,
    connect_port: Option<unsafe extern "C" fn(Handle, c_ulong, *mut f32)>,
    activate: Option<unsafe extern "C" fn(Handle)>,
    run: Option<unsafe extern "C" fn(Handle, c_ulong)>,
    run_adding: Option<unsafe extern "C" fn(Handle, c_ulong)>,
    set_run_adding_gain: Option<unsafe extern "C" fn(Handle, f32)>,
    deactivate: Option<unsafe extern "C" fn(Handle)>,
    cleanup: Option<unsafe extern "C" fn(Handle)>,
}
// Enthaelt nur Zeiger auf unveraenderliche Daten.
unsafe impl Sync for Descriptor {}

struct Names([*const c_char; 3]);
unsafe impl Sync for Names {}

const INPUT: c_int = 1;
const OUTPUT: c_int = 2;
const CONTROL: c_int = 4;
const AUDIO: c_int = 8;
/// begrenzt nach unten und oben, ganze Zahlen, Vorgabe 0
const WHOLE_FROM_ZERO: c_int = 0x1 | 0x2 | 0x20 | 0x200;
const HARD_REALTIME: c_int = 4;

static PORTS: [c_int; 3] = [INPUT | AUDIO, OUTPUT | AUDIO, INPUT | CONTROL];
static NAMES: Names = Names([c"In".as_ptr(), c"Out".as_ptr(), c"Staerke".as_ptr()]);
static HINTS: [RangeHint; 3] = [
    RangeHint { hint: 0, low: 0.0, high: 0.0 },
    RangeHint { hint: 0, low: 0.0, high: 0.0 },
    RangeHint { hint: WHOLE_FROM_ZERO, low: 0.0, high: 3.0 },
];

static DESCRIPTOR: Descriptor = Descriptor {
    // Bereich fuer eigene Zwecke, nicht bei der LADSPA-Liste angemeldet
    unique_id: 505,
    label: c"rauschfilter".as_ptr(),
    properties: HARD_REALTIME,
    name: c"AE5 Studio Rauschfilter".as_ptr(),
    maker: c"AE5 Studio".as_ptr(),
    copyright: c"GPL-2.0-or-later".as_ptr(),
    port_count: 3,
    port_descriptors: PORTS.as_ptr(),
    port_names: NAMES.0.as_ptr(),
    port_range_hints: HINTS.as_ptr(),
    implementation_data: null_mut(),
    instantiate: Some(instantiate),
    connect_port: Some(connect_port),
    activate: Some(activate),
    run: Some(run),
    run_adding: None,
    set_run_adding_gain: None,
    deactivate: None,
    cleanup: Some(cleanup),
};

struct Instance {
    ports: [*mut f32; 3],
    rate: f32,
    dsp: Denoiser,
}

unsafe extern "C" fn instantiate(_: *const Descriptor, rate: c_ulong) -> Handle {
    let rate = rate as f32;
    Box::into_raw(Box::new(Instance { ports: [null_mut(); 3], rate, dsp: Denoiser::new(rate) })).cast()
}

unsafe extern "C" fn connect_port(h: Handle, port: c_ulong, data: *mut f32) {
    if let Some(p) = (*h.cast::<Instance>()).ports.get_mut(port as usize) {
        *p = data;
    }
}

unsafe extern "C" fn activate(h: Handle) {
    let i = &mut *h.cast::<Instance>();
    i.dsp = Denoiser::new(i.rate);
}

unsafe extern "C" fn run(h: Handle, count: c_ulong) {
    let i = &mut *h.cast::<Instance>();
    let [input, output, control] = i.ports;
    if output.is_null() {
        return;
    }
    let strength = if control.is_null() { 0.0 } else { *control };
    // Ein- und Ausgang duerfen derselbe Speicher sein, darum ueber Zeiger statt ueber Slices.
    let read = (0..count as usize).map(|n| if input.is_null() { 0.0 } else { *input.add(n) });
    let mut n = 0;
    i.dsp.run(read, |v| {
        *output.add(n) = v;
        n += 1;
    }, strength.clamp(0.0, 3.0).round() as usize);
}

unsafe extern "C" fn cleanup(h: Handle) {
    drop(Box::from_raw(h.cast::<Instance>()));
}

/// Einstiegspunkt, den jeder LADSPA-Wirt sucht
#[no_mangle]
pub extern "C" fn ladspa_descriptor(index: c_ulong) -> *const Descriptor {
    if index == 0 { &DESCRIPTOR } else { null() }
}
