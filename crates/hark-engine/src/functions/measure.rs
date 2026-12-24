//! Functions that compute a number, or a list, from their argument.

use std::cmp::Ordering;
use std::collections::HashSet;

use crate::value::Value;

/// Shannon entropy, in bits per byte.
pub(crate) fn entropy(text: &[u8]) -> f64 {
    let mut counts = [0_u64; 256];
    for &b in text {
        counts[usize::from(b)] += 1;
    }
    let total = text.len() as f64;
    let entropy: f64 = counts
        .iter()
        .filter(|&&count| count > 0)
        .map(|&count| {
            let share = count as f64 / total;
            -share * share.log2()
        })
        .sum();
    // Text of one repeated byte gives -0.
    entropy.max(0.0)
}

pub(crate) fn abs(value: &Value) -> Value {
    match value {
        Value::Int(value) => value
            .checked_abs()
            .map_or_else(|| Value::from((*value as f64).abs()), Value::Int),
        value => value.as_f64().map(f64::abs).into(),
    }
}

/// The total. It is an integer if every item is, and the total fits in one.
pub(crate) fn sum(items: &[Value]) -> Value {
    let whole = items.iter().try_fold(0_i64, |total, item| match item {
        Value::Int(value) => total.checked_add(*value),
        _ => None,
    });
    whole.map_or_else(
        || {
            numbers(items)
                .map(|numbers| numbers.iter().sum::<f64>())
                .into()
        },
        Value::Int,
    )
}

/// The item that every other item compares to as `wanted` or equal.
pub(crate) fn extreme(items: &[Value], wanted: Ordering) -> Value {
    let Some((first, rest)) = items.split_first() else {
        return Value::Undefined;
    };
    if !matches!(first, Value::Int(_) | Value::Float(_) | Value::Time(_)) {
        return Value::Undefined;
    }
    let mut best = first;
    for item in rest {
        match item.order(best) {
            Some(order) if order == wanted => best = item,
            Some(_) => {}
            None => return Value::Undefined,
        }
    }
    best.clone()
}

pub(crate) fn mean(items: &[Value]) -> Value {
    numbers(items)
        .filter(|numbers| !numbers.is_empty())
        .map(|numbers| mean_of(&numbers))
        .into()
}

/// The population standard deviation.
pub(crate) fn stddev(items: &[Value]) -> Value {
    numbers(items)
        .filter(|numbers| !numbers.is_empty())
        .map(|numbers| {
            let mean = mean_of(&numbers);
            let squares: Vec<f64> = numbers.iter().map(|n| (n - mean).powi(2)).collect();
            mean_of(&squares).sqrt()
        })
        .into()
}

/// The items without repeats, in the order they first appear.
pub(crate) fn distinct(items: Vec<Value>) -> Value {
    let mut seen = HashSet::new();
    let unique = items.into_iter().filter(|item| {
        let mut key = Vec::new();
        item.key(&mut key);
        seen.insert(key)
    });
    Value::list(unique.collect())
}

/// The difference between each item and the one before it.
pub(crate) fn deltas(items: &[Value]) -> Value {
    let differences: Option<Vec<Value>> = items
        .windows(2)
        .map(|pair| match pair {
            [Value::Time(a), Value::Time(b)] => Some(Value::from(b.since(*a))),
            [Value::Int(a), Value::Int(b)] if b.checked_sub(*a).is_some() => {
                Some(Value::Int(b - a))
            }
            [a, b] => Some(Value::from(b.as_f64()? - a.as_f64()?)),
            _ => None,
        })
        .collect();
    differences.map_or(Value::Undefined, Value::list)
}

fn numbers(items: &[Value]) -> Option<Vec<f64>> {
    items.iter().map(Value::as_f64).collect()
}

fn mean_of(numbers: &[f64]) -> f64 {
    numbers.iter().sum::<f64>() / numbers.len() as f64
}

#[cfg(test)]
mod tests {
    use crate::functions::{assert_holds, assert_undefined};

    #[test]
    fn strings_are_measured() {
        assert_holds(&[
            r#"len("é") == 2"#,
            r#"entropy("aaaa") == 0 and entropy("abcd") == 2 and entropy("") == 0"#,
            r#"md5("abc") == "900150983cd24fb0d6963f7d28e17f72""#,
            r#"sha1("abc") == "a9993e364706816aba3e25717850c26c9cd0d89d""#,
            r#"sha256("abc") startswith "ba7816bf8f01cfea""#,
        ]);
    }

    #[test]
    fn lists_are_measured() {
        assert_holds(&[
            "abs(-3) == 3 and abs(-1.5) == 1.5",
            "sum([1, 2, 3]) == 6 and sum([]) == 0 and sum([1, 0.5]) == 1.5",
            "min([3, 1.5, 2]) == 1.5 and max([3, 1, 2]) == 3",
            "mean([1, 2]) == 1.5 and stddev([2, 4, 4, 4, 5, 5, 7, 9]) == 2",
            r#"distinct(["b", "a", "b"]) == ["b", "a"]"#,
            "deltas([1, 4, 2]) == [3, -2] and deltas([1]) == [] and deltas([]) == []",
            r#"deltas([datetime("2026-01-01"), datetime("2026-01-02")]) == [1d]"#,
            r#"max([datetime("2026-01-01"), datetime("2026-01-02")]).date == "2026-01-02""#,
            "count([1, 2]) == 2",
        ]);
        assert_undefined(&[
            "min([])",
            "mean([])",
            "stddev([])",
            "sum([1, comment])",
            r#"min([json("\"a\"")])"#,
            "count(json(\"{}\"))",
        ]);
    }
}
