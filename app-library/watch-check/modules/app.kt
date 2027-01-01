import exact.app.*
import platform.WatchKit.WKApplication
import platform.WatchKit.WKInterfaceDevice

class Readout {
    suspend fun greeting(): String = Platform.mainThread { handles ->
        check(handles.application === WKApplication.sharedApplication())
        check(handles.device === WKInterfaceDevice.currentDevice())
        "Pulse"
    }
}

val exactApp = exactExport(::Readout, "greeting")
