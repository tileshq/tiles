//! The invisible screen's stream path on the recorded sessions
//! (`tiles_term::compose`): `split` is the first parser every byte of the
//! agent's output meets, `sniff::Splitter`, alone; `pipe` is the whole pipe
//! on one sink ([`tiles_bench::stream::pipe`]).

use std::hint::black_box;

use tiles_bench::session::Session;
use tiles_bench::{Settings, bench, stream};
use tiles_term::compose::route::Sink;
use tiles_term::compose::sniff::{Item, Splitter};
use tiles_term::compose::types::Rec;

/// The sinks that draw pictures, by bench name.
const SINKS: [(&str, Sink); 3] = [
    ("kitty", Sink::PlaceholderKitty),
    ("precut", Sink::Precut),
    ("sixel", Sink::Sixel),
];

/// Every read of `session` through one splitter: the pieces' bytes.
fn split(session: &Session) -> usize {
    let mut splitter = Splitter::default();
    let mut out = 0;
    for (_, rec) in &session.records {
        if let Rec::Out(bytes) = rec {
            splitter.feed(bytes, &mut |item| {
                out += match black_box(item) {
                    Item::Text(b) | Item::String(_, b, _) => b.len(),
                    Item::Csi(b, _) => b.len() + 1,
                    Item::Esc(..) | Item::Cut(_) => 1,
                    Item::Escape => 0,
                };
            });
        }
    }
    out
}

fn main() {
    let settings = Settings::from_args();
    let sessions = Session::all();
    for session in &sessions {
        let _ = bench(&settings, &format!("stream/split/{}", session.name), || {
            split(session)
        });
    }
    for session in &sessions {
        for (sink_name, which) in SINKS {
            let name = format!("stream/pipe/{}/{sink_name}", session.name);
            let _ = bench(&settings, &name, || {
                let mut out = 0;
                stream::pipe(session, which, |bytes| out += bytes.len());
                out
            });
        }
    }
}
