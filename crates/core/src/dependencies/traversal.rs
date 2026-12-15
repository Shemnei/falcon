use super::*;
use std::collections::VecDeque;

#[derive(Default, serde::Deserialize)]
#[serde(default)]
pub struct GraphQuery {
    pub root: String,
    pub perspective: String,
    pub direction: String,
    pub depth: Option<usize>,
    pub relation: String,
    pub q: String,
    pub target: String,
    pub page: usize,
}
#[derive(Serialize)]
pub struct GraphReport<'a> {
    pub nodes: Vec<&'a Node>,
    pub edges: Vec<&'a Link>,
    pub total: usize,
    pub depths: BTreeMap<&'a str, usize>,
    pub roots: Vec<&'a Node>,
    pub relations: BTreeSet<&'static str>,
}

impl Index {
    // Iterative Kosaraju: a long chain of work references must not exhaust the stack.
    pub(super) fn mark_cycles(&mut self) {
        let constraint = |e: &Link| matches!(e.relation, "Requires" | "Consumes" | "Declares");
        let mut visited = BTreeSet::new();
        let mut order = Vec::new();
        for root in self.outgoing.keys() {
            let mut stack = vec![(root, false)];
            while let Some((id, done)) = stack.pop() {
                if done {
                    order.push(id);
                    continue;
                }
                if !visited.insert(id) {
                    continue;
                }
                stack.push((id, true));
                for i in self.outgoing.get(id).into_iter().flatten() {
                    let edge = &self.edges[*i];
                    if constraint(edge) {
                        stack.push((&edge.to, false))
                    }
                }
            }
        }
        let mut components = BTreeMap::new();
        for root in order.into_iter().rev() {
            let mut stack = vec![root];
            while let Some(id) = stack.pop() {
                if components.contains_key(id) {
                    continue;
                }
                components.insert(id.clone(), root.clone());
                for i in self.incoming.get(id).into_iter().flatten() {
                    let edge = &self.edges[*i];
                    if constraint(edge) {
                        stack.push(&edge.from)
                    }
                }
            }
        }
        for e in &mut self.edges {
            e.cycle = constraint(e) && components[&e.from] == components[&e.to];
        }
    }
    pub fn explore<'a>(&'a self, query: &GraphQuery) -> GraphReport<'a> {
        let text = query.q.to_lowercase();
        let matches = |n: &Node| {
            text.is_empty()
                || n.label.to_lowercase().contains(&text)
                || n.detail.to_lowercase().contains(&text)
        };
        let visible = |e: &Link| match query.perspective.as_str() {
            "services" => e.relation == "Consumes",
            "work" => matches!(e.relation, "Implements" | "Requires" | "Related"),
            "blockers" => e.relation == "Requires" && e.status != "Satisfied",
            "packages" => matches!(
                e.relation,
                "Produces" | "Declares" | "Inventory" | "Candidate" | "Latest"
            ),
            _ => true,
        };
        let accepts = |e: &Link| {
            visible(e)
                && (query.relation.is_empty()
                    || query.relation == e.relation
                    || query.relation == "Cycles" && e.cycle)
        };
        let mut depths = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let mut indices = Vec::new();
        let mut parent = BTreeMap::new();
        if query.root.is_empty() {
            indices.extend(
                self.edges
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| {
                        accepts(e)
                            && (matches(&self.nodes[&e.from])
                                || matches(&self.nodes[&e.to])
                                || e.evidence.to_lowercase().contains(&text))
                    })
                    .map(|(i, _)| i),
            );
        } else if let Some(root) = self.nodes.get(&query.root) {
            let mut queue = VecDeque::from([root.id.as_str()]);
            depths.insert(root.id.as_str(), 0usize);
            while let Some(id) = queue.pop_front() {
                let depth = depths[id];
                if depth >= query.depth.unwrap_or(2).clamp(1, 12) {
                    continue;
                }
                for (map, reverse) in [(&self.outgoing, false), (&self.incoming, true)] {
                    if (reverse && query.direction == "upstream")
                        || (!reverse && query.direction == "downstream")
                    {
                        continue;
                    }
                    for &i in map.get(id).into_iter().flatten() {
                        let e = &self.edges[i];
                        if !accepts(e) || !seen.insert(i) {
                            continue;
                        }
                        let next = if reverse {
                            e.from.as_str()
                        } else {
                            e.to.as_str()
                        };
                        if !depths.contains_key(next) {
                            depths.insert(next, depth + 1);
                            queue.push_back(next);
                            parent.insert(next, (id, i));
                        }
                        if matches(&self.nodes[&e.from])
                            || matches(&self.nodes[&e.to])
                            || e.evidence.to_lowercase().contains(&text)
                        {
                            indices.push(i)
                        }
                    }
                }
            }
            if !query.target.is_empty() {
                indices.clear();
                let mut id = query.target.as_str();
                while let Some(&(prev, i)) = parent.get(id) {
                    indices.push(i);
                    id = prev;
                }
                indices.reverse();
            }
        }
        let total = indices.len();
        let edges: Vec<_> = indices
            .iter()
            .skip(query.page.saturating_mul(50))
            .take(50)
            .map(|&i| &self.edges[i])
            .collect();
        let ids: BTreeSet<_> = edges
            .iter()
            .flat_map(|e| [e.from.as_str(), e.to.as_str()])
            .chain([query.root.as_str()])
            .collect();
        let nodes = ids.iter().filter_map(|id| self.nodes.get(*id)).collect();
        depths.retain(|id, _| ids.contains(id));
        let roots = self
            .nodes
            .values()
            .filter(|n| {
                matches(n)
                    && match query.perspective.as_str() {
                        "work" | "blockers" => matches!(n.kind, "PR" | "Issue" | "Reference"),
                        "services" => n.kind == "Service",
                        _ => n.kind == "Service" || !text.is_empty(),
                    }
            })
            .take(100)
            .collect();
        GraphReport {
            nodes,
            edges,
            total,
            depths,
            roots,
            relations: self
                .edges
                .iter()
                .filter(|e| visible(e))
                .map(|e| e.relation)
                .collect(),
        }
    }
}
