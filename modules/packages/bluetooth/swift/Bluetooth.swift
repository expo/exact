import CoreBluetooth
import ExactAppModules
import ExactModules
import UIKit

final class ExactBluetoothModule: ExactModule {
  private let radio: CoreRadio
  private let central: Central
  private var observers = [NSObjectProtocol]()

  required init(context: ExactModuleContext) {
    let queue = DispatchQueue(label: "exact.bluetooth")
    let radio = CoreRadio(queue)
    self.radio = radio
    central = Central(radio: radio, queue: queue)
    super.init(context: context)
    let center = NotificationCenter.default
    for (name, hidden) in [
      (UIApplication.didEnterBackgroundNotification, true),
      (UIApplication.willEnterForegroundNotification, false),
    ] {
      observers.append(
        center.addObserver(forName: name, object: nil, queue: nil) { _ in
          queue.async { radio.visibility(hidden) }
        })
    }
  }

  func requestBluetooth(context: CallContext, args: ExactBluetooth_RequestBluetoothArgs)
    async throws -> Bool
  {
    let radio = self.radio
    return await withCheckedContinuation { reply in
      central.queue.async { radio.request(reply) }
    }
  }

  func state(context: CallContext) -> Feed<BluetoothState> { central.state() }

  func scan(context: CallContext, args: ExactBluetooth_ScanStreamInput) -> Feed<ScanResult> {
    central.scan(args.services)
  }

  func notifications(context: CallContext, args: ExactBluetooth_NotificationsStreamInput) -> Feed<
    Packet
  > {
    central.notifications(args.device, args.service, args.characteristic)
  }

  func write(context: CallContext, args: ExactBluetooth_WriteArgs) async throws -> Bool {
    let central = self.central
    return try await withCheckedThrowingContinuation { reply in
      central.queue.async {
        central.enqueue(args.device, args.service, args.characteristic, args.value) { error in
          if let error {
            reply.resume(throwing: failure(error))
          } else {
            reply.resume(returning: true)
          }
        }
      }
    }
  }

  override func destroy() {
    for observer in observers { NotificationCenter.default.removeObserver(observer) }
    central.close()
  }
}

private func cb(_ id: UUID) -> CBUUID {
  let text = id.uuidString
  if text.hasSuffix("-0000-1000-8000-00805F9B34FB") {
    let short = text.prefix(8)
    return CBUUID(string: String(short.hasPrefix("0000") ? short.suffix(4) : short))
  }
  return CBUUID(nsuuid: id)
}

// Create the first manager only after a press or a previous grant. Reading state
// alone must not put up the system prompt.
private final class CoreRadio: NSObject, Radio, CBCentralManagerDelegate, @unchecked Sendable {
  let queue: DispatchQueue
  private var manager: CBCentralManager?
  private var report: ((RadioEvent) -> Void)?
  private var waiting = [CheckedContinuation<Bool, Never>]()
  private var hidden = false
  private var known = [UUID: String]()

  init(_ queue: DispatchQueue) { self.queue = queue }

  func start(_ report: @escaping (RadioEvent) -> Void) {
    self.report = report
    visibility(false)
  }

  private func activate() {
    if manager == nil {
      manager = CBCentralManager(
        delegate: self, queue: queue, options: [CBCentralManagerOptionShowPowerAlertKey: false])
    }
  }

  func visibility(_ hidden: Bool) {
    self.hidden = hidden
    guard report != nil else { return }
    if CBManager.authorization != .allowedAlways {
      report?(.state("unauthorized"))
    } else {
      activate()
      if let manager { centralManagerDidUpdateState(manager) }
    }
  }

  func request(_ reply: CheckedContinuation<Bool, Never>) {
    guard report != nil, !hidden, manager?.state != .unsupported else {
      return reply.resume(returning: false)
    }
    if CBManager.authorization == .notDetermined {
      waiting.append(reply)
      activate()
    } else {
      visibility(false)
      reply.resume(returning: CBManager.authorization == .allowedAlways)
    }
  }

  func centralManagerDidUpdateState(_ central: CBCentralManager) {
    guard central.state != .unsupported else {
      report?(.state("unsupported"))
      for reply in waiting { reply.resume(returning: false) }
      waiting.removeAll()
      return
    }
    guard CBManager.authorization != .notDetermined else { return }
    let allowed = CBManager.authorization == .allowedAlways
    for reply in waiting { reply.resume(returning: allowed) }
    waiting.removeAll()
    let status =
      switch central.state {
      case .unauthorized: "unauthorized"
      case .unsupported: "unsupported"
      case .poweredOn: hidden ? "off" : "on"
      default: "off"
      }
    report?(.state(allowed ? status : "unauthorized"))
  }

  func scan(_ services: Set<UUID>) {
    guard let manager, manager.state == .poweredOn else { return }
    if manager.isScanning { manager.stopScan() }
    if !services.isEmpty {
      manager.scanForPeripherals(
        withServices: services.map(cb),
        options: [CBCentralManagerScanOptionAllowDuplicatesKey: true])
    }
  }

  func centralManager(
    _ central: CBCentralManager, didDiscover peripheral: CBPeripheral,
    advertisementData ad: [String: Any], rssi: NSNumber
  ) {
    guard central.isScanning else { return }
    let services = [CBAdvertisementDataServiceUUIDsKey, CBAdvertisementDataOverflowServiceUUIDsKey]
      .flatMap { ad[$0] as? [CBUUID] ?? [] }.compactMap { try? uuid($0.uuidString) }
    let name = ad[CBAdvertisementDataLocalNameKey] as? String ?? peripheral.name ?? ""
    let id = known[peripheral.identifier] ?? UUID().uuidString
    if known.count == 128, known[peripheral.identifier] == nil, let first = known.keys.first {
      known[first] = nil
    }
    known[peripheral.identifier] = id
    report?(.found(id, name, rssi.int64Value, Set(services)))
  }

  func connect(_ id: String, _ report: @escaping (LinkEvent) -> Void) -> Connection? {
    guard let device = known.first(where: { $0.value == id })?.key else { return nil }
    let link = Gatt(device, queue, report)
    return Connection(send: link.send, close: link.close)
  }

  func stop() {
    report = nil
    scan([])
    manager?.delegate = nil
    manager = nil
    for reply in waiting { reply.resume(returning: false) }
    waiting.removeAll()
  }
}

// A fresh delegate and manager isolate late callbacks from a previous connection.
private final class Gatt: NSObject, CBCentralManagerDelegate, CBPeripheralDelegate {
  let id: UUID
  let report: (LinkEvent) -> Void
  private var manager: CBCentralManager!
  private var device: CBPeripheral?
  private var pending: Command?
  private var connected = false

  init(_ id: UUID, _ queue: DispatchQueue, _ report: @escaping (LinkEvent) -> Void) {
    self.id = id
    self.report = report
    super.init()
    manager = CBCentralManager(
      delegate: self, queue: queue, options: [CBCentralManagerOptionShowPowerAlertKey: false])
  }

  func centralManagerDidUpdateState(_ central: CBCentralManager) {
    switch central.state {
    case .poweredOn:
      guard device == nil else { return }
      guard let peripheral = central.retrievePeripherals(withIdentifiers: [id]).first else {
        return report(.failed("Disconnected"))
      }
      device = peripheral
      peripheral.delegate = self
      central.connect(peripheral)
    case .unauthorized: report(.failed("PermissionDenied"))
    case .unknown: break
    default: report(.failed("Disconnected"))
    }
  }

  func centralManager(_ central: CBCentralManager, didConnect peripheral: CBPeripheral) {
    connected = true
    run()
  }

  func centralManager(
    _ central: CBCentralManager, didFailToConnect peripheral: CBPeripheral, error: Error?
  ) {
    report(.failed("Disconnected"))
  }

  func centralManager(
    _ central: CBCentralManager, didDisconnectPeripheral peripheral: CBPeripheral, error: Error?
  ) {
    report(.failed(CBManager.authorization == .allowedAlways ? "Disconnected" : "PermissionDenied"))
  }

  func send(_ command: Command) {
    pending = command
    run()
  }

  private var key: Attribute? {
    switch pending {
    case .notify(let key, _), .write(let key, _): key
    case nil: nil
    }
  }

  private func run() {
    guard connected, let device, let key else { return }
    guard let service = device.services?.first(where: { $0.uuid == cb(key.service) }) else {
      return device.discoverServices([cb(key.service)])
    }
    guard let value = service.characteristics?.first(where: { $0.uuid == cb(key.characteristic) })
    else {
      return device.discoverCharacteristics([cb(key.characteristic)], for: service)
    }
    switch pending {
    case .notify(_, let enabled):
      guard !value.properties.intersection([.notify, .indicate]).isEmpty else {
        return report(.failed("GattError"))
      }
      device.setNotifyValue(enabled, for: value)
    case .write(_, let bytes):
      guard value.properties.contains(.write),
        bytes.count <= device.maximumWriteValueLength(for: .withResponse)
      else { return report(.failed("GattError")) }
      device.writeValue(bytes, for: value, type: .withResponse)
    case nil: break
    }
  }

  func peripheral(_ peripheral: CBPeripheral, didDiscoverServices error: Error?) {
    guard error == nil, let key,
      peripheral.services?.contains(where: { $0.uuid == cb(key.service) }) == true
    else { return report(.failed("NotFound")) }
    run()
  }

  func peripheral(
    _ peripheral: CBPeripheral, didDiscoverCharacteristicsFor service: CBService, error: Error?
  ) {
    guard error == nil, let key,
      service.characteristics?.contains(where: { $0.uuid == cb(key.characteristic) }) == true
    else { return report(.failed("NotFound")) }
    run()
  }

  private func attribute(_ value: CBCharacteristic) -> Attribute? {
    guard let service = value.service else { return nil }
    return try? Attribute(service.uuid.uuidString, value.uuid.uuidString)
  }

  func peripheral(
    _ peripheral: CBPeripheral, didUpdateNotificationStateFor value: CBCharacteristic, error: Error?
  ) {
    guard case .notify(let key, let enabled) = pending, key == attribute(value) else { return }
    pending = nil
    report(error == nil && value.isNotifying == enabled ? .done : .failed("GattError"))
  }

  func peripheral(
    _ peripheral: CBPeripheral, didWriteValueFor value: CBCharacteristic, error: Error?
  ) {
    guard case .write(let key, _) = pending, key == attribute(value) else { return }
    pending = nil
    report(error == nil ? .done : .failed("GattError"))
  }

  func peripheral(
    _ peripheral: CBPeripheral, didUpdateValueFor value: CBCharacteristic, error: Error?
  ) {
    guard error == nil, let bytes = value.value, let key = attribute(value) else {
      return report(.failed("GattError"))
    }
    report(.packet(key, bytes))
  }

  func close() {
    manager.delegate = nil
    device?.delegate = nil
    if let device, manager.state == .poweredOn { manager.cancelPeripheralConnection(device) }
  }
}
