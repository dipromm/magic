use pyo3::prelude::*;

/// Versión del motor.
#[pyfunction]
fn version() -> &'static str {
    engine::version()
}

/// Lee una carta v2 desde JSON y la devuelve como dict. Error de esquema: `ValueError` con la ruta.
#[pyfunction]
fn parse_card(py: Python<'_>, json: &str) -> PyResult<Py<PyAny>> {
    let card = engine::schema::parse_card(json).map_err(pyo3::exceptions::PyValueError::new_err)?;
    let text = serde_json::to_string(&card)
        .map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))?;
    py.import("json")?
        .call_method1("loads", (text,))
        .map(|o| o.unbind())
}

#[pymodule]
fn magic_engine(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(version, m)?)?;
    m.add_function(wrap_pyfunction!(parse_card, m)?)?;
    Ok(())
}
