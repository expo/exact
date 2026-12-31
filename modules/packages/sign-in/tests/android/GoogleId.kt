package com.google.android.libraries.identity.googleid

class GetSignInWithGoogleOption(val client: String, val nonce: String?) {
    class Builder(private val client: String) {
        private var nonce: String? = null
        fun setNonce(value: String) = apply { nonce = value }
        fun build() = GetSignInWithGoogleOption(client, nonce)
    }
}
