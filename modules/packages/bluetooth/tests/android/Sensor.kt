package exact.modules.exact_bluetooth

import exact.android.ExactCallFailure
import java.util.UUID
import kotlin.coroutines.*

private class Sensor : Radio {
    val scans = mutableListOf<Set<UUID>>()
    val connections = mutableListOf<LinkEvents>()
    val sent = mutableListOf<Command>()
    var closed = 0
    lateinit var events: RadioEvents
    override fun refresh() {}
    override fun start(events: RadioEvents) {
        this.events = events
        events.state("on")
    }
    override fun scan(services: Set<UUID>) { scans.add(services) }
    override fun connect(id: String, events: LinkEvents): Connection {
        connections.add(events)
        return object : Connection {
            override fun send(command: Command) { sent.add(command) }
            override fun close() { closed++ }
        }
    }
    override fun close() {}
}

private class Answer<T>(body: suspend () -> T) : Continuation<T> {
    override val context = EmptyCoroutineContext
    var result: Result<T>? = null
    init { body.startCoroutine(this) }
    override fun resumeWith(result: Result<T>) {
        check(this.result == null)
        this.result = result
    }
    fun failed(code: String) = check((result?.exceptionOrNull() as? ExactCallFailure)?.code == code)
}

fun main() {
    val sensor = Sensor()
    val timers = mutableListOf<() -> Unit>()
    val central = Central(sensor) { callback -> timers.add(callback) }
    val key = Attribute("180D", "2A37")
    check(key == Attribute("0000180d-0000-1000-8000-00805f9b34fb", "2a37"))
    val states = central.state()
    check(Answer { states.next() }.result!!.getOrThrow().status == "on")
    val empty = central.scan(emptyList())
    Answer { empty.next() }.failed("InvalidServices")
    val scan = central.scan(listOf("180D"))
    check(sensor.scans.last() == setOf(key.service))
    sensor.events.found("strap", "Band", -51, setOf(key.service))
    check(Answer { scan.next() }.result!!.getOrThrow().devices.single().id == "strap")
    scan.close()
    check(sensor.scans.last().isEmpty())
    fun read() = central.notifications("strap", "180D", "2A37")
    val a = read()
    val b = read()
    val first = sensor.connections.single()
    check(sensor.sent.single() == Command.Notify(key, true))
    first.done()
    for (n in listOf(72, 72, 73)) first.packet(key, byteArrayOf(0, n.toByte()))
    first.failed("Disconnected")
    for (reader in listOf(a, b)) {
        val packets = List(3) { Answer { reader.next() }.result!!.getOrThrow() }
        check(packets.map { it.value } == listOf("0048", "0048", "0049"))
        check(packets.map { it.sequence } == listOf(1L, 2L, 3L))
        Answer { reader.next() }.failed("Disconnected")
    }
    val burst = read()
    check(sensor.closed == 1 && sensor.connections.size == 2)
    first.failed("Disconnected")
    val second = sensor.connections.last()
    second.done()
    repeat(33) { second.packet(key, byteArrayOf(1)) }
    repeat(32) { check(Answer { burst.next() }.result!!.getOrThrow().sequence == it + 1L) }
    Answer { burst.next() }.failed("OverflowError")
    val live = read()
    sensor.events.state("unauthorized")
    Answer { live.next() }.failed("PermissionDenied")
    check(Answer { states.next() }.result!!.getOrThrow().status == "unauthorized")
    sensor.events.state("on")
    fun write(value: String) = Answer { central.write("strap", "180D", "2A39", value) }
    val one = write("01")
    val two = write("02")
    check(one.result == null && two.result == null)
    check((sensor.sent.last() as Command.Write).bytes.single() == 1.toByte())
    sensor.connections.last().done()
    check(one.result!!.getOrThrow() && two.result == null)
    check((sensor.sent.last() as Command.Write).bytes.single() == 2.toByte())
    sensor.connections.last().failed("Disconnected")
    two.failed("Disconnected")
    val slow = write("03")
    timers.toList().forEach { it() }
    slow.failed("Timeout")
    val shared = read()
    val other = read()
    val before = sensor.closed
    sensor.connections.last().done()
    shared.close()
    check(sensor.closed == before)
    other.close()
    check(sensor.sent.last() == Command.Notify(key, false))
    sensor.connections.last().done()
    check(sensor.closed == before + 1)
    central.close()
}
