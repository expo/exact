package exact.modules.exact_age_range

import android.app.Activity
import com.google.android.gms.tasks.Task
import com.google.android.play.agesignals.*
import com.google.android.play.agesignals.model.AgeSignalsErrorCode as ErrorCode
import com.google.android.play.agesignals.model.AgeSignalsStatus as Access
import com.google.android.play.agesignals.model.ApplicableAgeFeature
import com.google.android.play.agesignals.model.SignificantChangeStatus as Change
import exact.android.ExactModuleContext
import kotlin.coroutines.Continuation
import kotlin.coroutines.cancellation.CancellationException
import kotlin.coroutines.suspendCoroutine

private fun absent(status: String) = PlayAgeSignals(
    status = status, lowerBound = null, upperBound = null, significantChangeStatus = null,
)

private fun playFailure(code: Int) = absent(when (code) {
    ErrorCode.PLAY_SERVICES_NOT_FOUND -> "playServicesMissing"
    ErrorCode.PLAY_SERVICES_VERSION_OUTDATED -> "playServicesOutdated"
    ErrorCode.PLAY_STORE_NOT_FOUND -> "playStoreMissing"
    ErrorCode.PLAY_STORE_VERSION_OUTDATED -> "playStoreOutdated"
    ErrorCode.NETWORK_ERROR -> "networkError"
    ErrorCode.API_NOT_AVAILABLE, ErrorCode.DEVICE_NOT_SUPPORTED,
    ErrorCode.APP_NOT_OWNED, ErrorCode.SDK_VERSION_OUTDATED -> "unavailable"
    else -> "failed"
})

private fun playRange(result: AgeSignalsResult): PlayAgeSignals {
    val lower = result.ageLower()?.toLong()
    return PlayAgeSignals(
        status = if (lower == null) "unknown" else "shared",
        lowerBound = lower,
        upperBound = if (lower == null) null else result.ageUpper()?.toLong(),
        significantChangeStatus = when (result.significantChangeStatus()) {
            Change.APPROVED -> "approved"
            Change.PENDING -> "pending"
            Change.DECLINED -> "declined"
            else -> null
        },
    )
}

// Both the default Task listener and call retirement run on the main thread.
private suspend fun <T> ExactModuleContext.awaitPlay(start: () -> Task<T>): T =
    suspendCoroutine { continuation ->
        var pending: Continuation<T>? = continuation
        fun finish(result: Result<T>) {
            val reply = pending ?: return
            pending = null
            reply.resumeWith(result)
        }
        onStop { finish(Result.failure(CancellationException())) }
        if (pending != null) {
            runCatching {
                start().addOnCompleteListener { task ->
                    // Retirement clears the context before main runs its cleanup.
                    if (androidContext == null) finish(Result.failure(CancellationException()))
                    else if (task.isSuccessful) finish(Result.success(task.result))
                    else finish(Result.failure(task.exception ?: CancellationException()))
                }
            }.onFailure { finish(Result.failure(it)) }
        }
    }

internal suspend fun requestPlayAgeSignals(context: ExactModuleContext, mandatoryOnly: Boolean): PlayAgeSignals {
    val activity = context.androidContext as? Activity ?: return absent("unavailable")
    try {
        val manager = AgeSignalsManagerFactory.create(activity.applicationContext)
        if (mandatoryOnly) {
            val applicable = context.awaitPlay {
                manager.getApplicableAgeFeatures(ApplicableAgeFeaturesRequest.builder().build())
            }
            if (ApplicableAgeFeature.MANDATORY_SHARING !in applicable.features()) return absent("notRequired")
        }
        if (!context.resumed || activity.isFinishing || activity.isDestroyed) return absent("unavailable")
        val access = context.awaitPlay {
            manager.requestAgeSignalsAccess(AgeSignalsAccessRequest.builder().setActivity(activity).build())
        }
        return when (access.ageSignalsStatus()) {
            Access.SHARED -> playRange(context.awaitPlay {
                manager.checkAgeSignals(AgeSignalsRequest.builder().build())
            })
            Access.NOT_SHARED -> absent("notShared")
            Access.VERIFICATION_REQUIRED -> absent("verificationRequired")
            else -> absent("unknown")
        }
    } catch (error: AgeSignalsException) {
        return playFailure(error.errorCode)
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
        return absent("failed")
    }
}
