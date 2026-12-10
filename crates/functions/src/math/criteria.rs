// Modified by Socratics, 2026: `=` criteria are looked up in the host's `CriteriaIndex` when it keeps one. See MODIFICATIONS.md.
use std::borrow::Cow;
use std::rc::Rc;
use std::sync::Arc;

use super::{Arg, Array, CellError, Criterion, Ctx, R, Value, as_array, has, num_val};
use crate::criteria::CriteriaIndex;

// ---------------------------------------------------------------------------------------------
// Criteria aggregates

/// The host's index of a criteria block (see [`Ctx::criteria_index`]), when the argument is an
/// array the host may keep one for.
fn index_of(ctx: &mut dyn Ctx, v: &Value) -> Option<Arc<CriteriaIndex>> {
    match v {
        Value::Array(a) => ctx.criteria_index(a),
        _ => None,
    }
}

/// The positions (row-major, ascending) every (range, criteria) pair accepts. An `=` criterion
/// whose block the host keeps an index of gives its cells directly; when one does, the shortest
/// such list is tested against the other pairs, instead of every cell against every pair.
fn criteria_positions(a: &[Arg], first_pair: usize, rows: usize, cols: usize, ctx: &mut dyn Ctx) -> R<Vec<usize>> {
    let rest = a.get(first_pair..).unwrap_or(&[]);
    if rest.is_empty() || rest.len() % 2 != 0 {
        return Err(CellError::Value);
    }
    // A text criterion over 255 characters is `#VALUE!` only when there is a single criteria
    // pair. With two or more pairs Excel matches its first 255 characters instead.
    let single_pair = rest.len() == 2;
    let mut pairs: Vec<(Cow<'_, Array>, Rc<Criterion>, &Value)> = Vec::with_capacity(rest.len() / 2);
    for pair in rest.chunks(2) {
        let (Some(range), Some(crit)) = (pair.first(), pair.get(1)) else { return Err(CellError::Value) };
        let r = as_array(&range.value);
        if r.rows != rows || r.cols != cols {
            return Err(CellError::Value);
        }
        let scalar = crit.value.scalar();
        let c = Criterion::parse_arg_shared(&scalar, !single_pair)?;
        pairs.push((r, c, &range.value));
    }
    // Every criterion an equality: one lookup in an index of all the blocks together.
    if pairs.len() >= 2 && pairs.iter().all(|(_, c, v)| c.indexed() && matches!(v, Value::Array(_))) {
        let blocks: Vec<Arc<Array>> = pairs.iter().filter_map(|(_, _, v)| if let Value::Array(a) = v { Some(a.clone()) } else { None }).collect();
        if let Some(index) = ctx.multi_criteria_index(&blocks)
            && let Some(found) = index.positions(pairs.iter().map(|(_, c, _)| &**c))
        {
            return Ok(found.iter().map(|&p| p as usize).collect());
        }
    }
    // The shortest list of positions an index gives, and the pair it answers for.
    let mut best: Option<(usize, Arc<CriteriaIndex>, usize)> = None;
    for (i, (_, c, value)) in pairs.iter().enumerate() {
        if !c.indexed() {
            continue;
        }
        let Some(index) = index_of(ctx, value) else { continue };
        let Some(found) = index.positions(c).map(<[u32]>::len) else { continue };
        if best.as_ref().is_none_or(|(_, _, shortest)| found < *shortest) {
            best = Some((i, index, found));
        }
    }
    if let Some((j, index, _)) = best {
        let found = index.positions(&pairs[j].1).unwrap_or_default();
        return Ok(found
            .iter()
            .map(|&p| p as usize)
            .filter(|&p| pairs.iter().enumerate().all(|(i, (r, c, _))| i == j || r.data.get(p).is_some_and(|v| c.matches(v))))
            .collect());
    }
    let mut mask = vec![true; rows.saturating_mul(cols)];
    for (r, c, _) in &pairs {
        for (m, v) in mask.iter_mut().zip(r.iter()) {
            if *m && !c.matches(v) {
                *m = false;
            }
        }
    }
    Ok(mask.iter().enumerate().filter(|(_, m)| **m).map(|(p, _)| p).collect())
}

/// Numbers in `target` at `positions` (errors at matched positions propagate).
fn numbers_at(target: &Array, positions: &[usize]) -> R<Vec<f64>> {
    let mut out = Vec::with_capacity(positions.len());
    for &p in positions {
        match target.data.get(p) {
            Some(Value::Number(n)) => out.push(*n),
            Some(Value::Error(e)) => return Err(*e),
            _ => {}
        }
    }
    Ok(out)
}

pub(super) fn countifs(a: &[Arg], c: &mut dyn Ctx) -> R<Value> {
    let first = as_array(&crate::util::arg(a, 0)?.value);
    let positions = criteria_positions(a, 0, first.rows, first.cols, c)?;
    num_val(positions.len() as f64)
}

/// The values of the `*IFS` target range at the positions its pairs accept.
fn ifs_numbers(a: &[Arg], c: &mut dyn Ctx) -> R<Vec<f64>> {
    let target = as_array(&crate::util::arg(a, 0)?.value);
    let positions = criteria_positions(a, 1, target.rows, target.cols, c)?;
    numbers_at(&target, &positions)
}

pub(super) fn sumifs(a: &[Arg], c: &mut dyn Ctx) -> R<Value> {
    num_val(ifs_numbers(a, c)?.iter().sum())
}

pub(super) fn averageifs(a: &[Arg], c: &mut dyn Ctx) -> R<Value> {
    let v = ifs_numbers(a, c)?;
    if v.is_empty() {
        return Err(CellError::Div0);
    }
    num_val(v.iter().sum::<f64>() / v.len() as f64)
}

pub(super) fn maxifs(a: &[Arg], c: &mut dyn Ctx) -> R<Value> {
    let v = ifs_numbers(a, c)?;
    num_val(v.iter().copied().reduce(f64::max).unwrap_or(0.0))
}

pub(super) fn minifs(a: &[Arg], c: &mut dyn Ctx) -> R<Value> {
    let v = ifs_numbers(a, c)?;
    num_val(v.iter().copied().reduce(f64::min).unwrap_or(0.0))
}

/// The positions (row-major, ascending) of `range` that `c` accepts, from the host's index of the
/// block when it keeps one.
fn single_positions(ctx: &mut dyn Ctx, arg: &Value, range: &Array, c: &Criterion) -> Vec<usize> {
    if c.indexed()
        && let Some(index) = index_of(ctx, arg)
        && let Some(found) = index.positions(c)
    {
        return found.iter().map(|&p| p as usize).collect();
    }
    range.data.iter().enumerate().filter(|(_, v)| c.matches(v)).map(|(p, _)| p).collect()
}

pub(super) fn countif(a: &[Arg], ctx: &mut dyn Ctx) -> R<Value> {
    let arg = &crate::util::arg(a, 0)?.value;
    let range = as_array(arg);
    let c = Criterion::parse_arg_shared(&crate::util::arg(a, 1)?.value.scalar(), false)?;
    num_val(single_positions(ctx, arg, &range, &c).len() as f64)
}

/// SUMIF / AVERAGEIF: matched numbers from the sum range, read at the criteria range's positions.
/// Excel sizes a sum range reference like the criteria range, anchored at its own top-left cell;
/// the evaluator does that resizing (it has the references), so cells line up one to one here.
fn if_numbers(a: &[Arg], ctx: &mut dyn Ctx) -> R<Vec<f64>> {
    let arg = &crate::util::arg(a, 0)?.value;
    let range = as_array(arg);
    let c = Criterion::parse_arg_shared(&crate::util::arg(a, 1)?.value.scalar(), false)?;
    let sum_range = if has(a, 2) { Some(as_array(&crate::util::arg(a, 2)?.value)) } else { None };
    let cols = range.cols.max(1);
    let mut out = Vec::new();
    for p in single_positions(ctx, arg, &range, &c) {
        let target = match &sum_range {
            Some(s) => s.get(p / cols, p % cols),
            None => range.data.get(p),
        };
        match target {
            Some(Value::Number(n)) => out.push(*n),
            Some(Value::Error(e)) => return Err(*e),
            _ => {}
        }
    }
    Ok(out)
}

pub(super) fn sumif(a: &[Arg], c: &mut dyn Ctx) -> R<Value> {
    num_val(if_numbers(a, c)?.iter().sum())
}

pub(super) fn averageif(a: &[Arg], c: &mut dyn Ctx) -> R<Value> {
    let v = if_numbers(a, c)?;
    if v.is_empty() {
        return Err(CellError::Div0);
    }
    num_val(v.iter().sum::<f64>() / v.len() as f64)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{Arg, Array, CriteriaIndex, Ctx, Value};
    use crate::criteria::MultiCriteriaIndex;
    use crate::util::testutil::TestCtx;

    /// A host that indexes every array it is asked about.
    struct Indexing(TestCtx);
    impl Ctx for Indexing {
        fn date_system(&self) -> gridcraft_core::DateSystem {
            self.0.date_system()
        }
        fn now_serial(&self) -> f64 {
            self.0.now_serial()
        }
        fn random(&mut self) -> f64 {
            self.0.random()
        }
        fn criteria_index(&mut self, values: &Arc<Array>) -> Option<Arc<CriteriaIndex>> {
            CriteriaIndex::build(values).map(Arc::new)
        }
        fn multi_criteria_index(&mut self, blocks: &[Arc<Array>]) -> Option<Arc<MultiCriteriaIndex>> {
            let refs: Vec<&Array> = blocks.iter().map(|b| b.as_ref()).collect();
            MultiCriteriaIndex::build(&refs).map(Arc::new)
        }
    }

    /// Positions an index of two blocks together finds for a pair of criteria are those both
    /// criteria accept, cell by cell (numeric text, case, 15-digit numbers included).
    #[test]
    fn an_index_of_blocks_together_finds_what_both_criteria_accept() {
        let a = Array::new(230, 1, column(230)).unwrap();
        let mut shifted = column(230);
        shifted.rotate_left(5);
        let b = Array::new(230, 1, shifted).unwrap();
        let index = MultiCriteriaIndex::build(&[&a, &b]).unwrap();
        let mut answered = 0;
        for x in criteria() {
            for y in criteria() {
                let (cx, cy) = (crate::criteria::Criterion::parse(&x), crate::criteria::Criterion::parse(&y));
                let scanned: Vec<u32> = (0..230).filter(|&i| cx.matches(&a.data[i]) && cy.matches(&b.data[i])).map(|i| i as u32).collect();
                if let Some(found) = index.positions([&cx, &cy].into_iter()) {
                    assert_eq!(found, scanned.as_slice(), "{x:?} and {y:?}");
                    answered += 1;
                }
            }
        }
        assert_eq!(answered, 20 * 20);
    }

    /// A column of every kind of value a criterion tells apart: numbers equal to 15 digits and
    /// not, -0, numeric text, text in other cases and scripts, booleans, errors and blanks.
    fn column(rows: usize) -> Vec<Value> {
        let kinds = [
            Value::Number(5.0),
            Value::Number(5.000000000000001),
            Value::Number(5.00000000000001),
            Value::Number(0.1 + 0.2),
            Value::Number(0.3),
            Value::Number(-0.0),
            Value::Number(0.0),
            Value::Number(1e300),
            Value::from("5"),
            Value::from("05"),
            Value::from(" 5"),
            Value::from("Revenue"),
            Value::from("REVENUE"),
            Value::from("revenue "),
            Value::from("\u{130}stanbul"),
            Value::from("istanbul"),
            Value::from("Stra\u{df}e"),
            Value::from("a*b"),
            Value::from("TRUE"),
            Value::Bool(true),
            Value::Error(gridcraft_core::CellError::NA),
            Value::Empty,
            Value::from(""),
        ];
        (0..rows).map(|i| kinds[(i * 7 + i / 3) % kinds.len()].clone()).collect()
    }

    fn criteria() -> Vec<Value> {
        let texts = [
            "5",
            "05",
            "=5",
            "5.000000000000001",
            "0.3",
            "0",
            "-0",
            "1e300",
            "Revenue",
            "=revenue",
            "revenue ",
            "istanbul",
            "\u{130}STANBUL",
            "strasse",
            "Stra\u{df}e",
            "a~*b",
            "a*b",
            "TRUE",
            "#N/A",
            "",
            "=",
            "<>5",
            ">4",
            "rev*",
            "?",
        ];
        let mut out: Vec<Value> = texts.iter().map(|t| Value::from(*t)).collect();
        out.extend([Value::Number(5.0), Value::Number(0.30000000000000004), Value::Number(-0.0), Value::Bool(true), Value::Empty]);
        out
    }

    fn array_arg(data: Vec<Value>) -> Arg {
        let rows = data.len();
        Arg { value: Value::Array(Arc::new(Array::new(rows, 1, data).unwrap())), from_ref: true, blank_value: false }
    }

    #[test]
    fn an_index_finds_exactly_the_cells_a_criterion_matches() {
        let values = Array::new(230, 1, column(230)).unwrap();
        let index = CriteriaIndex::build(&values).unwrap();
        let mut answered = 0;
        for v in criteria() {
            let c = crate::criteria::Criterion::parse(&v);
            let scanned: Vec<u32> = values.data.iter().enumerate().filter(|(_, x)| c.matches(x)).map(|(i, _)| i as u32).collect();
            match index.positions(&c) {
                Some(found) => {
                    assert_eq!(found, scanned.as_slice(), "criterion {v:?}");
                    answered += 1;
                }
                None => assert!(!c.indexed(), "criterion {v:?} is indexed but not answered"),
            }
        }
        // Every `=` with a number or plain text; not wildcards, comparisons, blanks or booleans.
        assert_eq!(answered, 20);
    }

    #[test]
    fn criteria_functions_give_the_same_results_with_an_index() {
        let rows = 230;
        let keys = column(rows);
        let other: Vec<Value> = (0..rows).map(|i| Value::from(if i % 3 == 0 { "x" } else { "y" })).collect();
        let amounts: Vec<Value> =
            (0..rows).map(|i| if i % 41 == 40 { Value::Error(gridcraft_core::CellError::Div0) } else { Value::Number(i as f64 * 1.1) }).collect();
        for c in criteria() {
            let crit = Arg::val(c.clone());
            let cases: Vec<(&str, Vec<Arg>)> = vec![
                ("COUNTIF", vec![array_arg(keys.clone()), crit.clone()]),
                ("SUMIF", vec![array_arg(keys.clone()), crit.clone(), array_arg(amounts.clone())]),
                ("AVERAGEIF", vec![array_arg(keys.clone()), crit.clone(), array_arg(amounts.clone())]),
                ("COUNTIFS", vec![array_arg(keys.clone()), crit.clone(), array_arg(other.clone()), Arg::val("x")]),
                ("SUMIFS", vec![array_arg(amounts.clone()), array_arg(other.clone()), Arg::val("y"), array_arg(keys.clone()), crit.clone()]),
                ("AVERAGEIFS", vec![array_arg(amounts.clone()), array_arg(keys.clone()), crit.clone()]),
                ("MAXIFS", vec![array_arg(amounts.clone()), array_arg(keys.clone()), crit.clone(), array_arg(other.clone()), Arg::val("x")]),
                ("MINIFS", vec![array_arg(amounts.clone()), array_arg(keys.clone()), crit.clone()]),
            ];
            for (name, args) in cases {
                let spec = crate::lookup(name).unwrap();
                let plain = crate::call(spec, &args, &mut TestCtx::default());
                let indexed = crate::call(spec, &args, &mut Indexing(TestCtx::default()));
                assert_eq!(format!("{plain:?}"), format!("{indexed:?}"), "{name} with {c:?}");
            }
        }
    }
}
