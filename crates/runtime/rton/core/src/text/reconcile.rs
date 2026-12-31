//! Plain text loses numeric widths. Only restore an old scalar if its text
//! projection still represents the current value. Never cast an edit to fit.
use std::collections::HashMap;

use serde_rton::{BinaryBlob, BinaryField, Rtid, Value};

pub(super) fn restore(current: &mut Value, original: &Value) {
    match (current, original) {
        (Value::Object(now), Value::Object(old)) => {
            // The common case also keeps duplicate keys distinct.
            if now.len() == old.len() && now.iter().zip(old).all(|(a, b)| a.0 == b.0) {
                for ((_, item), (_, before)) in now.iter_mut().zip(old) {
                    restore(item, before);
                }
            } else {
                for (index, before) in matches_by_name(
                    old.iter().map(|(k, v)| (k.as_str(), v)),
                    now.iter().map(|(k, _)| Some(k.as_str())),
                ) {
                    restore(&mut now[index].1, before);
                }
            }
        }
        (Value::Array(now), Value::Array(old)) => {
            if now.len() == old.len()
                && now.iter().zip(old).all(|(a, b)| identity(a) == identity(b))
            {
                for (item, before) in now.iter_mut().zip(old) {
                    restore(item, before);
                }
            } else {
                // An insertion or reorder invalidates positional matching.
                restore_scalar_edges(now, old);
                for (index, before) in matches_by_name(
                    old.iter().filter_map(|v| Some((identity(v)?, v))),
                    now.iter().map(identity),
                ) {
                    restore(&mut now[index], before);
                }
            }
        }
        (now, old) if same_projection(now, old) => *now = old.clone(),
        _ => {}
    }
}

/// A name must be unique on both sides once the field order has changed.
fn matches_by_name<'a, 'b>(
    old: impl Iterator<Item = (&'a str, &'a Value)>,
    now: impl Iterator<Item = Option<&'b str>>,
) -> Vec<(usize, &'a Value)> {
    let mut by_name = HashMap::new();
    for (name, value) in old {
        by_name
            .entry(name)
            .and_modify(|entry| *entry = None)
            .or_insert(Some((value, None)));
    }
    for (i, name) in now.enumerate() {
        if let Some(entry) = name.and_then(|s| by_name.get_mut(s))
            && let Some((_, index)) = entry
            && index.replace(i).is_some()
        {
            *entry = None;
        }
    }
    by_name
        .into_values()
        .flatten()
        .filter_map(|(value, i)| Some((i?, value)))
        .collect()
}

/// Restore unchanged scalar runs around a splice. When both ends would
/// match the same element, its original slot is ambiguous.
fn restore_scalar_edges(now: &mut [Value], old: &[Value]) {
    let pairs = now.iter().zip(old);
    let equal = |&(a, b): &(&Value, &Value)| {
        !matches!(a, Value::Array(_) | Value::Object(_)) && (a == b || same_projection(a, b))
    };
    let left = pairs.take_while(equal).count();
    let right = now
        .iter()
        .rev()
        .zip(old.iter().rev())
        .take_while(equal)
        .count();
    let overlap = (left + right).saturating_sub(now.len().min(old.len()));
    for (item, before) in now.iter_mut().zip(old).take(left - overlap) {
        restore(item, before);
    }
    for (item, before) in now
        .iter_mut()
        .rev()
        .zip(old.iter().rev())
        .take(right - overlap)
    {
        restore(item, before);
    }
}

fn identity(item: &Value) -> Option<&str> {
    let Value::Object(fields) = item else {
        return None;
    };
    fields
        .iter()
        .find_map(|(name, v)| match (name.as_str(), v) {
            ("id", Value::String(s)) => Some(s.as_str()),
            ("aliases", Value::Array(ids)) => match ids.first()? {
                Value::String(s) => Some(s.as_str()),
                _ => None,
            },
            _ => None,
        })
}

fn same_projection(now: &Value, old: &Value) -> bool {
    if let (Value::Rtid(id), Value::Rtid(original)) = (now, old) {
        // An alias such as "1.2.3" is indistinguishable from a UID in text.
        return id != original && original.to_string().parse::<Rtid>().as_ref().ok() == Some(id);
    }
    if std::mem::discriminant(now) == std::mem::discriminant(old) {
        return false;
    }
    match (now, old) {
        (Value::Double(d), Value::Float(f)) => {
            // 0.1f32 prints as "0.1". Merely casting a changed double back to
            // f32 would also match nearby edits, e.g. "0.100000002".
            (*d as f32).to_bits() == f.to_bits()
                && serde_json::to_string(f)
                    .ok()
                    .and_then(|s| s.parse::<f64>().ok())
                    == Some(*d)
        }
        (Value::Float(f), Value::Double(d)) => f64::from(*f).to_bits() == d.to_bits(),
        (Value::Rtid(id), Value::String(text)) => text.parse::<Rtid>().as_ref().ok() == Some(id),
        (Value::Binary(blob), Value::String(text)) => {
            text.parse::<BinaryBlob>().as_ref().ok() == Some(blob)
        }
        (Value::BinaryField(field), Value::String(text)) => {
            text.parse::<BinaryField>().as_ref().ok() == Some(field.as_ref())
        }
        _ => integer(now).is_some_and(|n| Some(n) == integer(old)),
    }
}

fn integer(x: &Value) -> Option<i128> {
    Some(match x {
        Value::Int8(v) => i128::from(*v),
        Value::UInt8(v) => i128::from(*v),
        Value::Int16(v) => i128::from(*v),
        Value::UInt16(v) => i128::from(*v),
        Value::Int32(v) => i128::from(*v),
        Value::UInt32(v) => i128::from(*v),
        Value::Int64(v) => i128::from(*v),
        Value::UInt64(v) => i128::from(*v),
        Value::VarIntI32(v) => i128::from(v.0),
        Value::VarIntU32(v) => i128::from(v.0),
        Value::VarIntI64(v) => i128::from(v.0),
        Value::VarIntU64(v) => i128::from(v.0),
        _ => return None,
    })
}
