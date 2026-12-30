package androidx.credentials.exceptions

open class GetCredentialException : Exception()
class GetCredentialCancellationException : GetCredentialException()
class NoCredentialException : GetCredentialException()
class GetCredentialProviderConfigurationException : GetCredentialException()
class GetCredentialUnsupportedException : GetCredentialException()
