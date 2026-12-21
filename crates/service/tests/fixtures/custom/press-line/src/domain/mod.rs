solverforge::planning_model! {
    root = "src/domain";

    // @solverforge:begin domain-exports
mod batch;
mod press;
mod plan;

pub use batch::Batch;
pub use press::Press;
pub use plan::Plan;
    // @solverforge:end domain-exports
}
