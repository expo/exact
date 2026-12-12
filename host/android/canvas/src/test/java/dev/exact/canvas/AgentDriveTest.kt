package dev.exact.canvas

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31], manifest = Config.NONE)
class AgentDriveTest {
    @Test fun recognizedSourceOperationsRouteToExactAgentBeforeKotlinDispatch() {
        val routed = listOf(
            """{"\u006fp":"prefer","op":"tree","ax":true,"faults":{"holdSource":"feed"}}""",
            """{"\u006fp":"pr\u0065fer","op":"tree","ax":true,"f\u0061ults":{"release\u0053ource":"feed"}}""",
            """{"\u006fp":"prefer","op":"clean_store","faults":{"holdSource":"feed"}}""",
            """{"\u006fp":"prefer","op":"moduleMotion","faults":{"releaseSource":"feed"}}""",
            """{"\u006fp":"prefer","op":"tap","faults":{"holdSource":"feed"}}""",
            """{"\u006fp":"prefer","op":"keyboard","await":"overlap","faults":{"holdSource":"feed"}}""",
            """{"\u006fp":"prefer","op":"tap","scrollDrag":true,"probe":true,"faults":{"holdSource":"feed"}}""",
            """{"op":"prefer","faults":{"holdSource":1}}""",
            """{"op":"prefer","faults":{"releaseSource":"feed"}""",
        )
        for (line in routed) {
            assertTrue("expected source op: $line", isSourceHoldOp(line))
            assertEquals("expected SourceHold route: $line", CarrierRoute.SourceHold, carrierRoute(line, hasFinger = true).first)
        }
    }

    @Test fun nonSourceOperationsKeepExistingKotlinDispatchAndMatchFirstMemberRules() {
        val axLines = listOf(
            """{"op":"tree","ax":true}""",
            """{"op":"tree","ax":true,"op":"prefer","faults":{"holdSource":"feed"}}""",
            """{"op":"prefer","faults":{},"op":"tree","ax":true,"other":{"holdSource":"feed"}}""",
            """{"op":"prefer","faults":null,"faults":{"holdSource":"feed"},"op":"tree","ax":true}""",
            """{"op":"prefer","faults":{"nested":{"holdSource":"feed"}},"op":"tree","ax":true}""",
            """{"op":"prefer","faults":{"fail":"holdSource"},"op":"tree","ax":true}""",
            """{"op":"prefer","faults":{"\"holdSource\":":"x"},"op":"tree","ax":true}""",
        )
        for (line in axLines) {
            assertFalse("must not match as source op: $line", isSourceHoldOp(line))
            assertEquals("expected Ax route: $line", CarrierRoute.Ax, carrierRoute(line, hasFinger = false).first)
        }
        for (malformed in listOf("", "[]", """{"\u006fp""", """{"op":"prefer","faults":{"hold\u0053ource\""")) {
            assertFalse("malformed input: $malformed", isSourceHoldOp(malformed))
        }
    }

    @Test fun backRequestRoutesToHostedBackUnlessMalformedOrFingerHeld() {
        for (valid in listOf(
            """{"op":"tap","back":true}""",
            """ { "back" : true , "op" : "tap" } """,
        )) {
            assertEquals("expected HostedBack: $valid", CarrierRoute.HostedBack, carrierRoute(valid, hasFinger = false).first)
        }
        for (malformed in listOf(
            """{"\u006fp":"tap","back":true}""",
            """{"op":"tap","back":true,"op":"tree","ax":true}""",
            """{"op":"tap","back":false}""",
            """{"op":"tap","back":null}""",
            """{"op":"tap","back":"true"}""",
            """{"op":"tap","back":1}""",
            """{"op":"tap","back":true,"id":7}""",
            """{"op":"tap","back":true,"back":false}""",
            """{"op":"tap","back":true}garbage""",
            """{"op":"tap","back":true}//comment""",
            """{"op":"tap","back":true,}""",
            """{op:"tap",back:true}""",
            """{"op":"tap"}""",
        )) {
            assertEquals("must fall through to Agent: $malformed", CarrierRoute.Agent, carrierRoute(malformed, hasFinger = false).first)
        }
        assertEquals(
            CarrierRoute.FingerTap,
            carrierRoute("""{"op":"tap","back":true}""", hasFinger = true).first,
        )
        assertEquals(
            CarrierRoute.Agent,
            carrierRoute("""{"op":"tap","back":false,"phase":"up"}""", hasFinger = true).first,
        )
        assertEquals(
            CarrierRoute.Agent,
            carrierRoute("""{"op":"tap",back:true,"phase":"up"}""", hasFinger = true).first,
        )
        assertEquals(
            CarrierRoute.Agent,
            carrierRoute("""{op:"tap",back:true,phase:"up"}""", hasFinger = true).first,
        )
        assertEquals(
            CarrierRoute.Agent,
            carrierRoute("""{op:"tap",back:false,scrollDrag:true,probe:true}""", hasFinger = false).first,
        )
        assertEquals(
            CarrierRoute.Agent,
            carrierRoute("""{"op":"tap","back":true,"op":"clean_store"}""", hasFinger = false).first,
        )
        assertEquals(
            CarrierRoute.Agent,
            carrierRoute(
                """{"op":"tree","op":"tap","back":true,"op":"clean_store","store":"example"}""",
                hasFinger = false,
            ).first,
        )
        assertEquals(
            CarrierRoute.Agent,
            carrierRoute(
                """{"op":"tree","op":/*c*/"tap","back":true,"op":"clean_store","store":"example"}""",
                hasFinger = false,
            ).first,
        )
        assertEquals(
            CarrierRoute.Agent,
            carrierRoute(
                """{"op":"tree","back":true,"op":"clean_store","store":"example"}""",
                hasFinger = false,
            ).first,
        )
        assertEquals(
            CarrierRoute.Agent,
            carrierRoute(
                """{"op":"clean_store","store":"first","\u0073tore":"second"}""",
                hasFinger = false,
            ).first,
        )
        assertEquals(
            CarrierRoute.CleanStore,
            carrierRoute(
                """{"op":"clean_store","store":"example"}""",
                hasFinger = false,
            ).first,
        )
    }
}
