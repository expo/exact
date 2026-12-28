import AppKit
import AudioToolbox
import CoreAudio
import ExactAppModules
import ExactModules
import Foundation
import UniformTypeIdentifiers

final class SystemAudioModule: ExactModule {
  private let recorder = ProcessRecorder()
  private var pending: URL?
  private var stopping = false
  private var panel: NSSavePanel?
  private var destroyed = false

  func startProcessRecording(
    context: CallContext, args: LocalSystemAudio_StartProcessRecordingArgs
  ) async throws -> Bool {
    guard !destroyed else { throw CancellationError() }
    guard !stopping, pending == nil else {
      throw refusal("Finish saving the last recording with stopProcessRecording first.")
    }
    guard #available(macOS 14.2, *) else {
      throw refusal("Process recording needs macOS 14.2 or later.")
    }
    guard let pid = pid_t(exactly: args.pid), pid > 0, pid != getpid() else {
      throw refusal("Choose the PID of another process playing audio.")
    }
    try await recorder.start(pid)
    return true
  }

  func stopProcessRecording(
    context call: CallContext, args: LocalSystemAudio_StopProcessRecordingArgs
  ) async throws -> Bool {
    guard !stopping else { throw ModuleCallError.busy(resource: "save panel") }
    stopping = true
    defer {
      stopping = false
      if destroyed { discard() }
    }
    if pending == nil { pending = try await recorder.stop() }
    guard !destroyed, let url = pending else { throw CancellationError() }
    try Task.checkCancellation()
    let window = try self.context.window(call)
    let panel = NSSavePanel()
    self.panel = panel
    defer { self.panel = nil }
    panel.nameFieldStringValue = "Recording.caf"
    panel.allowedContentTypes = [.init(filenameExtension: "caf")!]
    let answer = await panel.beginSheetModal(for: window)
    guard answer == .OK, let destination = panel.url else {
      discard()
      return false
    }
    guard !destroyed else { throw CancellationError() }
    try Task.checkCancellation()
    try await Task.detached {
      try Data(contentsOf: url, options: .alwaysMapped).write(to: destination, options: .atomic)
    }.value
    discard()
    return true
  }

  private func discard() {
    if let pending { try? FileManager.default.removeItem(at: pending) }
    pending = nil
  }

  override func destroy() {
    destroyed = true
    if !stopping { discard() }
    panel?.cancel(nil)
    Task { [recorder] in await recorder.destroy() }
  }
}

private func refusal(_ reason: String) -> ModuleCallError {
  .declaredRefusal(reason: reason)
}

private func check(_ status: OSStatus, _ operation: String) throws {
  guard status == noErr else {
    throw refusal("Could not \(operation) (Core Audio \(status)).")
  }
}

// Serialize setup and teardown off the main actor, including a stop during a permission prompt.
private actor ProcessRecorder {
  private var destroyed = false
  private var tap = AudioObjectID(kAudioObjectUnknown)
  private var device = AudioObjectID(kAudioObjectUnknown)
  private var callback: AudioDeviceIOProcID?
  private var output: RecordingFile?

  @available(macOS 14.2, *)
  static func source(_ process: AudioObjectID) -> CATapDescription {
    let description = CATapDescription(stereoMixdownOfProcesses: [process])
    description.isPrivate = true
    description.name = "Process recording"
    if #available(macOS 26, *) { description.isProcessRestoreEnabled = false }
    return description
  }

  @available(macOS 14.2, *)
  func start(_ pid: pid_t) throws {
    guard !destroyed else { throw CancellationError() }
    guard output == nil else { throw ModuleCallError.busy(resource: "process audio") }
    try Task.checkCancellation()
    var address = AudioObjectPropertyAddress(
      mSelector: kAudioHardwarePropertyTranslatePIDToProcessObject,
      mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
    var process = AudioObjectID(kAudioObjectUnknown)
    var size = UInt32(MemoryLayout.size(ofValue: process))
    var selected = pid
    guard
      AudioObjectGetPropertyData(
        AudioObjectID(kAudioObjectSystemObject), &address, UInt32(MemoryLayout<pid_t>.size),
        &selected, &size, &process) == noErr, process != kAudioObjectUnknown
    else { throw refusal("Choose a running process that has opened audio.") }

    let description = Self.source(process)
    do {
      try check(AudioHardwareCreateProcessTap(description, &tap), "tap the selected process")
      let settings: [String: Any] = [
        kAudioAggregateDeviceNameKey: description.name,
        kAudioAggregateDeviceUIDKey: UUID().uuidString,
        kAudioAggregateDeviceIsPrivateKey: true,
        kAudioAggregateDeviceTapAutoStartKey: true,
        kAudioAggregateDeviceTapListKey: [[kAudioSubTapUIDKey: description.uuid.uuidString]],
      ]
      try check(
        AudioHardwareCreateAggregateDevice(settings as CFDictionary, &device),
        "create a private recording device")
      var format = AudioStreamBasicDescription()
      size = UInt32(MemoryLayout.size(ofValue: format))
      address.mSelector = kAudioTapPropertyFormat
      try check(
        AudioObjectGetPropertyData(tap, &address, 0, nil, &size, &format),
        "read the tap format")
      let file = try RecordingFile(format)
      output = file
      try check(
        AudioDeviceCreateIOProcIDWithBlock(&callback, device, nil) {
          @Sendable _, input, _, _, _ in file.append(input)
        }, "connect the recorder")
      try check(
        AudioDeviceStart(device, callback), "start capture. Check System Audio Recording access")
      try Task.checkCancellation()
    } catch {
      try? disconnect()
      throw error
    }
  }

  func stop() throws -> URL {
    guard let file = output else { throw refusal("Start a process recording first.") }
    try disconnect()
    return try file.finish()
  }

  func destroy() {
    destroyed = true
    try? disconnect()
  }

  private func disconnect() throws {
    var status = noErr
    if let callback {
      AudioDeviceStop(device, callback)
      status = AudioDeviceDestroyIOProcID(device, callback)
      self.callback = nil
    }
    if device != kAudioObjectUnknown {
      let result = AudioHardwareDestroyAggregateDevice(device)
      if status == noErr { status = result }
      device = AudioObjectID(kAudioObjectUnknown)
    }
    if #available(macOS 14.2, *), tap != kAudioObjectUnknown {
      let result = AudioHardwareDestroyProcessTap(tap)
      if status == noErr { status = result }
      tap = AudioObjectID(kAudioObjectUnknown)
    }
    output = nil
    try check(status, "release the recording device")
  }
}

// Only the serial I/O callback writes, and finish runs after its removal.
private final class RecordingFile: @unchecked Sendable {
  let url = FileManager.default.temporaryDirectory.appendingPathComponent(
    UUID().uuidString + ".caf")
  private let stride: UInt32
  private var file: ExtAudioFileRef?
  private var status = noErr
  private var received = false
  private var saved = false

  init(_ format: AudioStreamBasicDescription) throws {
    guard format.mFormatID == kAudioFormatLinearPCM, format.mBytesPerFrame > 0 else {
      throw refusal("The tap did not supply PCM audio.")
    }
    stride = format.mBytesPerFrame
    var disk = format
    if disk.mFormatFlags & kAudioFormatFlagIsNonInterleaved != 0 {
      disk.mFormatFlags &= ~kAudioFormatFlagIsNonInterleaved
      disk.mBytesPerPacket *= disk.mChannelsPerFrame
      disk.mBytesPerFrame *= disk.mChannelsPerFrame
    }
    try check(
      ExtAudioFileCreateWithURL(url as CFURL, kAudioFileCAFType, &disk, nil, 0, &file),
      "create a recording")
    var client = format
    try check(
      ExtAudioFileSetProperty(
        file!, kExtAudioFileProperty_ClientDataFormat,
        UInt32(MemoryLayout.size(ofValue: format)), &client), "set the tap format")
    try check(ExtAudioFileWriteAsync(file!, 0, nil), "prepare the recording buffer")
  }

  func append(_ buffers: UnsafePointer<AudioBufferList>) {
    guard buffers.pointee.mNumberBuffers > 0 else { return }
    let frames = buffers.pointee.mBuffers.mDataByteSize / stride
    guard status == noErr, frames > 0 else { return }
    received = true
    status = ExtAudioFileWriteAsync(file!, frames, buffers)
  }

  func finish() throws -> URL {
    try check(status, "write the recording")
    guard received else {
      throw refusal("No audio buffers arrived. Check the process and capture permission.")
    }
    let result = ExtAudioFileDispose(file!)
    file = nil
    try check(result, "finish the recording")
    saved = true
    return url
  }

  deinit {
    if let file { ExtAudioFileDispose(file) }
    if !saved { try? FileManager.default.removeItem(at: url) }
  }
}
