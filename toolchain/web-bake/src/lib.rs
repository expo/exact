//! The optional Rust data evaluator for static web publication.
mod interpreter;
pub use interpreter::{Batch, Module};

use exact_data_seam::{DataError, DataSource};
use exact_plan::{Plan, Value};
use serde::Serialize;
use std::collections::BTreeSet;

struct ResourceQueries {
    module: Module,
    names: BTreeSet<String>,
    work: Work,
}

impl Module {
    pub fn resource_queries(self, plan: &Plan) -> impl DataSource + Send {
        let resources: BTreeSet<_> = plan.resources.iter().map(|r| plan.str(r.source)).collect();
        let names = exact_core_plan::app_source_names(plan)
            .filter(|name| resources.contains(name))
            .map(str::to_owned)
            .collect();
        ResourceQueries {
            module: self,
            names,
            work: Work::default(),
        }
    }
}

impl DataSource for ResourceQueries {
    fn query(&mut self, source: &str, args: &[Value]) -> Result<Value, DataError> {
        if !self.names.contains(source) {
            return Err(DataError::UnknownSource(source.into()));
        }
        let request =
            Value::record(vec![Value::str(source), Value::list(args.to_vec())]).to_bytes();
        let mut batch = self.module.batch(&self.work);
        let failed = |e: Refusal| DataError::Interface(e.detail);
        let answer = batch.evaluate(&request).map_err(failed)?;
        batch.finish().map_err(failed)?;
        Value::from_bytes(&answer).map_err(|e| DataError::Interface(e.to_string()))
    }
}

pub const MAX_VALUE_BYTES: usize = 16 << 20;
pub const MAX_MEMORY_BYTES: usize = 64 << 20;
const MAX_TABLE_ELEMENTS: u64 = 1 << 20;

#[derive(Debug, Serialize)]
pub struct Refusal {
    pub id: &'static str,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

impl Refusal {
    pub fn new(id: &'static str, detail: impl Into<String>) -> Self {
        Self {
            id,
            detail: detail.into(),
            source: None,
        }
    }

    pub fn at(mut self, source: &str) -> Self {
        self.source = Some(source.into());
        self
    }
}

/// Work is counted only in development builds of the toolchain part.
#[derive(Default)]
pub struct Work {
    #[cfg(debug_assertions)]
    counts: [std::cell::Cell<usize>; 3],
}

impl Work {
    pub fn built(&self) {
        #[cfg(debug_assertions)]
        self.count(0);
    }

    #[cfg(debug_assertions)]
    fn count(&self, operation: usize) {
        self.counts[operation].set(self.counts[operation].get() + 1);
    }

    #[cfg(debug_assertions)]
    pub fn counts(&self) -> [usize; 3] {
        self.counts.each_ref().map(std::cell::Cell::get)
    }
}
