func withGlassAvailability(_ bits: UInt32) -> UInt32 {
  if #available(iOS 26, macOS 26, *) { return bits | (1 << 28) }
  return bits
}
