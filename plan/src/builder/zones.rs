use super::*;

impl PlanBuilder {
    /// Add a set of named TZif rules once, even when several aliases share them.
    pub fn time_zones<'a>(&mut self, zones: impl Iterator<Item = (&'a str, &'a [u8])>) {
        let mut rules = HashMap::new();
        for row in &self.plan.time_zones {
            rules.insert(self.plan.bytes(row.rules).to_vec(), row.rules);
        }
        for (name, data) in zones {
            let name = name.to_ascii_lowercase();
            let Err(index) = self
                .plan
                .time_zones
                .binary_search_by(|row| self.plan.str(row.name).cmp(&name))
            else {
                continue;
            };
            let name = self.str(&name);
            let rules = *rules.entry(data.to_vec()).or_insert_with(|| {
                self.push_data_bytes(data)
            });
            self.plan
                .time_zones
                .insert(index, TimeZonesRow { name, rules });
        }
    }
}
