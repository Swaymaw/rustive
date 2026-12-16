#[path = "support/summary.rs"]
mod summary;

fn main() {
    // %% [md] Neighbors and the working directory
    // This notebook imports a sibling Rust module and loads a UTF-8 data file.
    // Run all cells, then edit the input and run **Read** again.

    // %% Read
    let values = std::fs::read_to_string("measurements.txt")
        .unwrap()
        .lines()
        .map(|line| line.parse::<i32>().unwrap())
        .collect::<Vec<_>>();

    // %% Report
    println!("Total: {}", summary::total(&values));

    // %% Write an output beside the notebook
    std::fs::write("summary.txt", format!("total={}\n", summary::total(&values))).unwrap();
}
