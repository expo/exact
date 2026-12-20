package exact.modules.exact_oauth

import exact.runtime.CallContext
import exact.runtime.CallOrigin
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ExactOAuthSignOutTest {
    private class Provider(val refreshToken: String?) : OAuthTransport {
        val revoked = mutableListOf<String>()

        override fun signIn(issuer: String, codeChallenge: String, codeVerifier: String, state: String) =
            ExchangeOutcome(TokenBundle("access", 1), refreshToken, state)

        override fun refresh(issuer: String, refreshToken: String) = error("unexpected refresh")

        override fun revoke(issuer: String, token: String) {
            revoked.add(token)
        }
    }

    @Test
    fun signOutRevokesTheRefreshOrAccessTokenOnce() = runBlocking {
        val context = CallContext(1, 1, 1, 1, CallOrigin.APP, false, true)
        val args = ExactOauth_SignInArgs("https://issuer.example")
        for ((refresh, expected) in listOf(null to "access", "" to "access", "refresh" to "refresh")) {
            val provider = Provider(refresh)
            val session = ExactOAuthSession(provider)
            session.signIn(context, args)
            val first = session.signOut(SignOutOptions())
            val second = session.signOut(SignOutOptions())
            assertEquals("two sign-outs must revoke exactly one token", listOf(expected), provider.revoked)
            assertTrue(first.revoked)
            assertFalse(second.revoked)
        }
    }
}
