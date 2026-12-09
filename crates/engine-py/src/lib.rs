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

fn to_py(py: Python<'_>, text: String) -> PyResult<Py<PyAny>> {
    py.import("json")?
        .call_method1("loads", (text,))
        .map(|o| o.unbind())
}

fn value_err(e: impl ToString) -> PyErr {
    pyo3::exceptions::PyValueError::new_err(e.to_string())
}

/// Forma canónica de una carta (texto JSON) como dict.
#[pyfunction]
fn canonicalize(py: Python<'_>, json: &str) -> PyResult<Py<PyAny>> {
    let card = engine::schema::parse_card(json).map_err(value_err)?;
    let text = serde_json::to_string(&engine::schema::canonicalize(&card)).map_err(value_err)?;
    to_py(py, text)
}

/// Errores y avisos: lista de `{level, path, message}`.
#[pyfunction]
fn validate(py: Python<'_>, json: &str) -> PyResult<Py<PyAny>> {
    let card = engine::schema::parse_card(json).map_err(value_err)?;
    let items: Vec<_> = engine::schema::validate(&card)
        .into_iter()
        .map(|i| {
            serde_json::json!({"level": i.level.as_str(), "path": i.path, "message": i.message})
        })
        .collect();
    to_py(py, serde_json::Value::Array(items).to_string())
}

/// Diferencias por ruta: lista de `{path, left, right}` (None si falta en ese lado).
#[pyfunction]
fn diff(py: Python<'_>, a: &str, b: &str) -> PyResult<Py<PyAny>> {
    let a = engine::schema::parse_card(a).map_err(value_err)?;
    let b = engine::schema::parse_card(b).map_err(value_err)?;
    let items: Vec<_> = engine::schema::diff(&a, &b)
        .into_iter()
        .map(|d| serde_json::json!({"path": d.path, "left": d.left, "right": d.right}))
        .collect();
    to_py(py, serde_json::Value::Array(items).to_string())
}

#[pymodule]
fn magic_engine(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(version, m)?)?;
    m.add_function(wrap_pyfunction!(parse_card, m)?)?;
    m.add_function(wrap_pyfunction!(canonicalize, m)?)?;
    m.add_function(wrap_pyfunction!(validate, m)?)?;
    m.add_function(wrap_pyfunction!(diff, m)?)?;
    Ok(())
}
