//! Cycle-safe substitution over the retained constructor graph.

use std::collections::{HashMap, HashSet};

use super::{Symbol, Type, TypeId};

pub(super) fn apply(
    types: &mut Vec<Type<'_>>,
    symbols: &[Symbol],
    typ: TypeId,
    substitutions: &HashMap<TypeId, TypeId>,
) -> TypeId {
    if substitutions.is_empty() {
        return typ;
    }
    // Find only the constructors affected by a replacement. Reverse edges
    // handle cycles without a recursion limit or repeated shared-path walks.
    let mut aliases = HashMap::new();
    let root = canonical(types, symbols, typ, &mut aliases);
    let mut pending = vec![root];
    let mut visited = HashSet::new();
    let mut parents = HashMap::<TypeId, Vec<TypeId>>::new();
    let mut changed = HashSet::new();
    let mut replacements = HashMap::new();
    while let Some(current) = pending.pop() {
        if !visited.insert(current) {
            continue;
        }
        if let Some(&replacement) = substitutions.get(&current) {
            replacements.insert(current, replacement);
            if replacement != current {
                changed.insert(current);
            }
            // Replacement graphs keep their identities: substitutions are
            // simultaneous rather than being applied again to replacements.
            continue;
        }
        let children: Vec<_> = match &types[current] {
            Type::Pointer(child)
            | Type::Array(child)
            | Type::Slice(child)
            | Type::Channel(child) => vec![*child],
            Type::Signature {
                params, results, ..
            } => params.iter().chain(results).copied().collect(),
            // Nominal types retain their identity. This walk does not expand
            // the scope of the adapter's supported type evidence.
            _ => Vec::new(),
        };
        for child in children {
            let child = canonical(types, symbols, child, &mut aliases);
            parents.entry(child).or_default().push(current);
            pending.push(child);
        }
    }
    pending.extend(changed.iter().copied());
    while let Some(child) = pending.pop() {
        for &parent in parents.get(&child).into_iter().flatten() {
            if changed.insert(parent) {
                pending.push(parent);
            }
        }
    }
    // Allocate changed identities before filling any edges. A rewritten cycle
    // then refers to its new graph, while shared branches keep one identity.
    for &current in &changed {
        replacements.entry(current).or_insert_with(|| {
            let replacement = types.len();
            types.push(Type::Unknown);
            replacement
        });
    }
    let child_type = |child: TypeId| replacements.get(&aliases[&child]).copied().unwrap_or(child);
    for &current in &changed {
        if substitutions.contains_key(&current) {
            continue;
        }
        let replacement = match &types[current] {
            Type::Pointer(child) => Type::Pointer(child_type(*child)),
            Type::Array(child) => Type::Array(child_type(*child)),
            Type::Slice(child) => Type::Slice(child_type(*child)),
            Type::Channel(child) => Type::Channel(child_type(*child)),
            Type::Signature {
                params,
                results,
                generics,
                variadic,
            } => Type::Signature {
                params: params.iter().map(|&child| child_type(child)).collect(),
                results: results.iter().map(|&child| child_type(child)).collect(),
                generics: generics.clone(),
                variadic: *variadic,
            },
            _ => continue,
        };
        types[replacements[&current]] = replacement;
    }
    replacements.get(&root).copied().unwrap_or(typ)
}

fn canonical(
    types: &[Type<'_>],
    symbols: &[Symbol],
    typ: TypeId,
    aliases: &mut HashMap<TypeId, TypeId>,
) -> TypeId {
    let mut current = typ;
    let mut path = Vec::new();
    let base = loop {
        if let Some(&base) = aliases.get(&current) {
            break base;
        }
        // A repeated unresolved symbol denotes a cycle. Every ordinary path
        // replaces this provisional unknown before the walk returns.
        aliases.insert(current, 0);
        path.push(current);
        match types[current] {
            Type::Symbol(symbol) => current = symbols[symbol].typ,
            _ => break current,
        }
    };
    for typ in path {
        aliases.insert(typ, base);
    }
    base
}

#[cfg(test)]
mod tests {
    use super::super::{NUMBER, Type};
    use super::apply;
    use std::collections::HashMap;

    #[test]
    fn unchanged_shared_constructor_graphs_reuse_the_original_identity() {
        let mut types = vec![
            Type::Unknown,
            Type::Parameter(0),
            Type::Basic(NUMBER),
            Type::Slice(2),
        ];
        types.push(Type::Signature {
            params: vec![3, 3],
            results: vec![3],
            generics: Vec::new(),
            variadic: false,
        });
        let original_count = types.len();
        let result = apply(&mut types, &[], 4, &HashMap::from([(1, 2)]));
        assert_eq!((result, types.len()), (4, original_count));
    }

    #[test]
    fn deep_shared_branches_are_substituted_once_without_recursion() {
        let mut types = vec![Type::Unknown, Type::Parameter(0), Type::Basic(NUMBER)];
        let mut branch = 1;
        for _ in 0..1024 {
            let next = types.len();
            types.push(Type::Slice(branch));
            branch = next;
        }
        let root = types.len();
        types.push(Type::Signature {
            params: vec![branch, branch],
            results: vec![branch],
            generics: Vec::new(),
            variadic: false,
        });
        let original_count = types.len();
        let result = apply(&mut types, &[], root, &HashMap::from([(1, 2)]));
        let Type::Signature {
            params, results, ..
        } = &types[result]
        else {
            panic!("expected signature");
        };
        assert_eq!((params[0], params[1]), (results[0], results[0]));
        let mut leaf = results[0];
        for _ in 0..1024 {
            let Type::Slice(child) = types[leaf] else {
                panic!("expected slice");
            };
            leaf = child;
        }
        assert_eq!((leaf, types.len() - original_count), (2, 1025));
    }

    #[test]
    fn changed_cycles_preserve_shared_edges_and_the_new_cycle() {
        let mut types = vec![
            Type::Unknown,
            Type::Parameter(0),
            Type::Basic(NUMBER),
            Type::Pointer(4),
        ];
        types.push(Type::Signature {
            params: vec![3, 1],
            results: vec![3],
            generics: Vec::new(),
            variadic: false,
        });
        let result = apply(&mut types, &[], 4, &HashMap::from([(1, 2)]));
        let Type::Signature {
            params, results, ..
        } = &types[result]
        else {
            panic!("expected signature");
        };
        assert_eq!((params[0], params[1]), (results[0], 2));
        assert!(matches!(types[results[0]], Type::Pointer(target) if target == result));
        assert!(matches!(&types[4], Type::Signature { params, .. } if params == &[3, 1]));
    }
}
