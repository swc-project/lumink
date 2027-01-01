//! Instruction and allocation profiles of the same operations as wall_time.

mod support;

use gungraun::{
    Callgrind, Dhat, DhatMetric, EventKind, LibraryBenchmarkConfig, library_benchmark,
    library_benchmark_group, main,
};
use lumink_core::{HighlightedDocument, Mode, StyledDocument, TokenStreams};
use support::{Pipeline, corpus::samples};

include!(concat!(env!("OUT_DIR"), "/cases.rs"));

macro_rules! measure {
    ($id:ident, $name:ident, $method:ident($($mode:ident)?) -> $out:ty) => {
        cases!($id, fn $name(pipeline: &mut Pipeline<'static, Adapter>) -> $out {
            pipeline.$method($(Mode::$mode)?)
        });
    };
}

macro_rules! profile {
    ($id:ident, semantic) => {
        measure!($id, collect_combined_zed, collect(Combined) -> TokenStreams);
        measure!($id, collect_semantic_only, collect(SemanticOnly) -> TokenStreams);
        profile!($id, syntax, collect_combined_zed, collect_semantic_only);
    };
    ($id:ident, syntax $(, $extra:ident)*) => {
        measure!($id, collect_syntax_only_zed, collect(SyntaxOnly) -> TokenStreams);
        measure!($id, collect_syntax_only_vscode, collect_vscode() -> TokenStreams);
        measure!($id, compose, compose() -> StyledDocument<'static>);
        measure!($id, highlight, highlight() -> HighlightedDocument<'static>);
        measure!($id, e2e, e2e() -> String);
        measure!($id, highlight_html, highlight_html() -> String);

        library_benchmark_group!(
            name = $id,
            benchmarks = [
                collect_syntax_only_zed, collect_syntax_only_vscode,
                $($extra,)* compose, highlight, e2e, highlight_html
            ]
        );
    };
}

macro_rules! register {
    ($($(#[$attr:meta])* $id:ident: $adapter:ty, $profile:ident;)*) => {
        mod groups {
            $(
                pub mod $id {
                    use super::super::*;
                    type Adapter = $adapter;
                    fn input(size: &str) -> &'static mut Pipeline<'static, Adapter> {
                        let language = stringify!($id).replace('_', "-");
                        let sample = samples()
                            .find(|s| s.language == language && s.size == size)
                            .unwrap();
                        // A case runs in its own process. Setup and drop stay outside the profile.
                        Box::leak(Box::new(Pipeline::new(sample.source)))
                    }
                    profile!($id, $profile);
                }
            )*
        }

        $(use groups::$id::$id;)*
        main!(
            config = LibraryBenchmarkConfig::default()
                .tool(Callgrind::with_args(["--branch-sim=no", "--cache-sim=no"]).format([EventKind::Ir]))
                .tool(Dhat::default().format([
                    DhatMetric::TotalBytes,
                    DhatMetric::TotalBlocks,
                    DhatMetric::AtTGmaxBytes
                ])),
            library_benchmark_groups = [$($id),*]
        );
    };
}

support::languages!(register);
