use pyo3::prelude::*;

/// Versión del motor.
#[pyfunction]
fn version() -> &'static str {
    engine::version()
}

#[pymodule]
fn magic_engine(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(version, m)?)?;
    Ok(())
}
