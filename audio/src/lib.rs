use anyhow::{Result, bail};

pub mod devices;
pub mod recording;

pub type Component<T> = (&'static str, fn(&mut T) -> Result<()>);

/// Run each independent loader once, in order, and report all failures together.
pub fn load_components<T>(state: &mut T, components: &[Component<T>]) -> Result<()> {
    let mut failures = Vec::new();
    for &(name, load) in components {
        if let Err(error) = load(state) {
            failures.push(format!("{name}: {error:#}"));
        }
    }

    if !failures.is_empty() {
        bail!("Failed to load components:\n{}", failures.join("\n"));
    }
    Ok(())
}
