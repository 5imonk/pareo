pub mod agg;
pub mod config;
pub mod eval_client;
pub mod mock_eval;
pub mod moo;
pub mod orchestrator;
pub mod region;
pub mod region_geom;
pub mod rng;
pub mod sampler;
pub mod space;
pub mod stop;
pub mod trial;

pub const PAREO_VERSION: &str = env!("CARGO_PKG_VERSION");
