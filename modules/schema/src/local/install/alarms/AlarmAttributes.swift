#if os(iOS)
  import AlarmKit

  @available(iOS 26.0, *)
  public struct ExactAlarmMetadata: AlarmMetadata {
    public init() {}
  }
#endif
