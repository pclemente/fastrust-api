fn main() -> Result<(), serde_json::Error> {
    println!(
        "{}",
        serde_json::to_string_pretty(&fastrust_starter::api().openapi())?
    );
    Ok(())
}
