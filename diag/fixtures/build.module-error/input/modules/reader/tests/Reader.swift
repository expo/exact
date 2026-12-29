import Testing

@Test @MainActor func normalize() async throws {
  try await withModule { call in
    _ = try await call("normalize", #"{"value":"text"}"#)
  }
}
