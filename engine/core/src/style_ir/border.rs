/// A border as a host paints it, a side at a time from the top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BorderPaint {
    /// Each side's painted width as bits, zero where it is not painted.
    pub widths: [u32; 4],
    /// Each painted side's light and dark colour.
    pub colours: [(u32, u32); 4],
    /// The painted sides whose colour is a role, which a scene row cannot carry.
    pub roles: u8,
}
impl BorderPaint {
    pub fn painted(&self) -> bool {
        self.widths != [0; 4]
    }
    /// Each side's width in points and its light and dark colour, as a host paints them;
    /// `None` where no side is painted. A painted side whose colour is a role is refused,
    /// because a paint row cannot carry a role; a product host whose platform carries roles
    /// publishes such a side as a colour role beside the paint instead.
    pub fn sides(&self) -> Result<Option<[(f32, u32, u32); 4]>, &'static str> {
        if !self.painted() {
            return Ok(None);
        }
        if self.roles != 0 {
            return Err("border needs a scene colour role");
        }
        Ok(Some(core::array::from_fn(|i| {
            let (light, dark) = self.colours[i];
            (f32::from_bits(self.widths[i]), light, dark)
        })))
    }
}
