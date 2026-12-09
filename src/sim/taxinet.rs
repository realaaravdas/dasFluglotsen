//! Taxiway network helpers: adjacency with taxiway labels, runway-edge detection, hold-short points and route validation.
//! Built once per airport; the radar UI and the simulation both use it so the player picks real taxiways.

use crate::data::airports::AirportDef;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Default)]
pub struct TaxiNet {
    /// node id -> [(neighbour id, taxiway label)]
    pub adj: HashMap<String, Vec<(String, String)>>,
    /// node id -> position [x, z]
    pub pos: HashMap<String, [f32; 2]>,
    /// edge labels that are runways (e.g. "10L")
    pub runway_labels: HashSet<String>,
    /// non-runway nodes adjacent to a runway edge: where aircraft must hold short
    pub hold_short: HashMap<String, String>, // node id -> runway label it protects
    pub gates: Vec<String>,
}

impl TaxiNet {
    pub fn build(ap: &AirportDef) -> Self {
        let mut net = TaxiNet::default();
        for r in ap.runways.iter() {
            net.runway_labels.insert(r.designator_a.to_string());
            net.runway_labels.insert(r.designator_b.to_string());
            net.runway_labels.insert(r.name.to_string());
            for part in r.name.split('/') {
                net.runway_labels.insert(part.to_string());
            }
        }
        for n in ap.taxi_nodes {
            net.pos.insert(n.id.to_string(), n.pos);
        }
        for e in ap.taxi_edges {
            if net.pos.contains_key(e.from) && net.pos.contains_key(e.to) {
                net.adj.entry(e.from.to_string()).or_default().push((e.to.to_string(), e.taxiway.to_string()));
                net.adj.entry(e.to.to_string()).or_default().push((e.from.to_string(), e.taxiway.to_string()));
            }
        }
        for e in ap.taxi_edges {
            let from_rw = net.runway_labels.contains(e.taxiway);
            if !from_rw {
                continue;
            }
            for end in [e.from, e.to] {
                // taxiway nodes touching this runway edge are the hold-short points
                if let Some(nb) = net.adj.get(end) {
                    for (m, lab) in nb {
                        if !net.runway_labels.contains(lab) {
                            net.hold_short.insert(m.clone(), e.taxiway.to_string());
                        }
                    }
                }
            }
        }
        net.gates = ap.gate_nodes().map(|n| n.id.to_string()).collect();
        net
    }

    pub fn neighbors(&self, id: &str) -> &[(String, String)] {
        self.adj.get(id).map(|v| v.as_slice()).unwrap_or(&[])
    }

    pub fn label(&self, a: &str, b: &str) -> Option<&str> {
        self.adj.get(a)?.iter().find(|(n, _)| n == b).map(|(_, l)| l.as_str())
    }

    pub fn is_runway_edge(&self, a: &str, b: &str) -> bool {
        self.label(a, b).map(|l| self.runway_labels.contains(l)).unwrap_or(false)
    }

    pub fn is_runway_node(&self, id: &str) -> bool {
        self.neighbors(id).iter().any(|(_, l)| self.runway_labels.contains(l))
    }

    /// Closest node to a world position (x, z), optionally excluding runway nodes.
    pub fn nearest(&self, p: [f32; 2], skip_runway: bool) -> Option<String> {
        let mut best: Option<(f32, &String)> = None;
        for (id, q) in &self.pos {
            if skip_runway && self.is_runway_node(id) {
                continue;
            }
            let d = (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2);
            if best.map(|b| d < b.0).unwrap_or(true) {
                best = Some((d, id));
            }
        }
        best.map(|b| b.1.clone())
    }

    /// Consecutive nodes must be connected by a taxiway edge.
    pub fn validate_route(&self, nodes: &[String]) -> Result<(), String> {
        if nodes.len() < 2 {
            return Err("Route needs at least two points".to_string());
        }
        for w in nodes.windows(2) {
            if self.label(&w[0], &w[1]).is_none() {
                return Err(format!("{} and {} are not connected by a taxiway", w[0], w[1]));
            }
        }
        Ok(())
    }

    /// "Alpha, Bravo" style readout: the distinct taxiway labels along the route in order.
    pub fn taxiways_along(&self, nodes: &[String]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for w in nodes.windows(2) {
            if let Some(l) = self.label(&w[0], &w[1]) {
                if out.last().map(|s| s.as_str()) != Some(l) {
                    out.push(l.to_string());
                }
            }
        }
        out
    }

    /// Pretty gate name from a node id ("G_G10" -> "G10").
    pub fn gate_name(id: &str) -> &str {
        id.strip_prefix("G_").unwrap_or(id)
    }
}
