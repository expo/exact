import exact.app.*
import exact.types.*

class StreamsApp {
    private var feed: Stream<Price>? = null

    suspend fun prices(out: Stream<Price>) {
        out.send(Price(amount = 10.0, currency = "USD"))
        sleepMs(5L)
        out.send(Price(amount = 20.0, currency = "USD"))
        out.send(Price(amount = 30.0, currency = "USD"))
        // The feed stays open, as a live one does.
        feed = out.keepOpen()
    }

    suspend fun ticks(out: EveryStream<Double>) {
        for (n in 1..5) {
            out.send(n.toDouble())
        }
        out.close()
    }

    suspend fun countTo(id: String, out: EveryStream<Double>) {
        for (n in 1..(id.length + 2)) {
            out.send(n.toDouble())
        }
    }

    suspend fun silent(out: Stream<Double>) {
    }

    suspend fun tableStream(out: Stream<Table<Row>>) {
        val b1 = TableBuilder(Row)
        b1.push(Row(id = 1.0, label = "alpha"))
        out.send(b1.finish())
        sleepMs(5L)
        val b2 = TableBuilder(Row)
        b2.push(Row(id = 1.0, label = "alpha"))
        b2.push(Row(id = 2.0, label = "beta"))
        out.send(b2.finish())
        out.close()
    }

    suspend fun bytesStream(out: Stream<Bytes>) {
        out.send(Bytes("first"))
        sleepMs(5L)
        out.send(Bytes("stream-bytes-ok"))
        out.close()
    }
}

val exactApp = exactExport(
    ::StreamsApp,
    "prices",
    "ticks",
    "tableStream",
    "bytesStream",
    "countTo",
    "silent",
)
