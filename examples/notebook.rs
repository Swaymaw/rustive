fn main() {
    // %% Load measurements
    let measurements: Vec<u32> = std::fs::read_to_string("measurements.txt")
        .expect("read measurements.txt")
        .split_whitespace()
        .map(|value| value.parse().expect("whole number"))
        .collect();
    println!("Loaded **{} measurements**.", measurements.len());

    // %% Pick a threshold
    let threshold = 20;

    // %% Filter measurements
    let selected = measurements
        .iter()
        .copied()
        .filter(|&value| value >= threshold)
        .collect::<Vec<_>>();

    // %% Report
    println!(
        "## Threshold report\n\n**{}** measurements meet the threshold of `{threshold}`.",
        selected.len()
    );
    for value in selected {
        println!("- {value}");
    }
}
