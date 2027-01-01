import exact.app.*
import exact.packages.Device

class PackagesApp {
    suspend fun probePackages(): String {
        val infoTask = fork { Device.getInfo() }
        val netTask = fork { Device.getNetwork() }
        val info = infoTask.await()
        val net = netTask.await()
        return "${info.os}:${info.logicalCpus.toLong()}:${net.connection.rawValue}:${net.revision.toLong()}"
    }

    suspend fun probeRefusal(): String = try {
        Device.getNetwork()
        "unexpected-ok"
    } catch (err: ExactError) {
        "refused:${err.code}"
    }
}

val exactApp = exactExport(::PackagesApp, "probePackages", "probeRefusal")
