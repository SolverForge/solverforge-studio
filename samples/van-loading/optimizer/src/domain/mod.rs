solverforge::planning_model! {
    root = "src/domain";

    // @solverforge:begin domain-exports
mod van;
mod crate_item;
mod plan;

pub use van::Van;
pub use crate_item::CrateItem;
pub use plan::Plan;
    // @solverforge:end domain-exports
}
