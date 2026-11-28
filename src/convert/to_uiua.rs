//! Python to Uiua conversions

use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyComplex, PyFloat, PyInt, PyList, PyString};
use uiua::{Complex, Value};

/// Convert Python object to Uiua Value
pub fn pyobject_to_uiua_value(py: Python<'_>, obj: &Bound<'_, PyAny>) -> PyResult<Value> {
    if obj.is_instance_of::<PyInt>() {
        if let Ok(n) = obj.extract::<u8>() {
            return Ok(Value::from(n));
        }
        return Ok(Value::from(obj.extract::<f64>()?));
    }
    if obj.is_instance_of::<PyFloat>() {
        return Ok(Value::from(obj.extract::<f64>()?));
    }
    if obj.is_instance_of::<PyComplex>() {
        let c = obj.cast::<PyComplex>()?;
        return Ok(Value::from(Complex::new(c.real(), c.imag())));
    }
    if obj.is_instance_of::<PyString>() {
        return Ok(Value::from(obj.extract::<&str>()?));
    }
    if obj.is_instance_of::<PyBytes>() {
        return Ok(Value::from(obj.extract::<Vec<u8>>()?));
    }
    if obj.is_instance_of::<PyList>() {
        return pylist_to_uiua_value(py, obj.cast::<PyList>()?);
    }

    Err(PyErr::new::<pyo3::exceptions::PyTypeError, _>(format!(
        "Cannot convert type {} to Uiua value",
        obj.get_type().name()?
    )))
}

/// Whether a value holds numeric elements (which Uiua can combine into one array)
fn is_numeric(value: &Value) -> bool {
    matches!(value, Value::Num(_) | Value::Byte(_) | Value::Complex(_))
}

/// Whether rows can be combined into a single array: same shape and compatible element types
fn rows_are_compatible(rows: &[Value]) -> bool {
    let Some(first) = rows.first() else {
        return true;
    };
    rows.iter().all(|row| {
        row.shape == first.shape
            && (std::mem::discriminant(row) == std::mem::discriminant(first)
                || (is_numeric(row) && is_numeric(first)))
    })
}

/// Combine rows into one array, or `None` if they don't form a well-defined array
fn try_from_row_values(rows: Vec<Value>) -> Option<Value> {
    rows_are_compatible(&rows).then(|| Value::from_row_values_infallible(rows))
}

/// Convert Python list to Uiua Value
fn pylist_to_uiua_value(py: Python<'_>, list: &Bound<'_, PyList>) -> PyResult<Value> {
    if list.is_empty() {
        return Ok(Value::from_row_values_infallible(Vec::<Value>::new()));
    }

    let first = list.get_item(0)?;

    // Try int array
    if first.is_instance_of::<PyInt>()
        && let Ok(bytes) = list
            .iter()
            .map(|item| item.extract::<u8>())
            .collect::<PyResult<Vec<_>>>()
    {
        let values: Vec<Value> = bytes.into_iter().map(Value::from).collect();
        return Ok(Value::from_row_values_infallible(values));
    }

    // Try float array
    if (first.is_instance_of::<PyInt>() || first.is_instance_of::<PyFloat>())
        && let Ok(nums) = list
            .iter()
            .map(|item| item.extract::<f64>())
            .collect::<PyResult<Vec<_>>>()
    {
        let values: Vec<Value> = nums.into_iter().map(Value::from).collect();
        return Ok(Value::from_row_values_infallible(values));
    }

    // Try string array
    if first.is_instance_of::<PyString>()
        && let Ok(strings) = list
            .iter()
            .map(|item| item.extract::<String>())
            .collect::<PyResult<Vec<_>>>()
    {
        let char_arrays: Vec<Value> = strings.iter().map(|s| Value::from(s.as_str())).collect();
        if let Some(value) = try_from_row_values(char_arrays) {
            return Ok(value);
        }
    }

    // Try homogeneous nested list
    if first.is_instance_of::<PyList>() {
        let row_values: PyResult<Vec<Value>> = list
            .iter()
            .map(|item| pylist_to_uiua_value(py, item.cast::<PyList>()?))
            .collect();
        if let Ok(rows) = row_values
            && let Some(value) = try_from_row_values(rows)
        {
            return Ok(value);
        }
    }

    // Fallback to boxed array
    pylist_to_boxed_uiua_value(py, list)
}

/// Convert Python list to boxed Uiua array
fn pylist_to_boxed_uiua_value(py: Python<'_>, list: &Bound<'_, PyList>) -> PyResult<Value> {
    let mut values = Vec::new();

    for item in list.iter() {
        let mut val = pyobject_to_uiua_value(py, &item)?;
        val.box_it();
        values.push(val);
    }

    // Every row is a boxed scalar, so they always combine
    Ok(Value::from_row_values_infallible(values))
}
