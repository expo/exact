package exact.modules.exact_in_app_browser

import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Bundle
import exact.android.ExactModuleContext
import java.net.IDN
import java.net.URI

internal suspend fun openBrowser(context: ExactModuleContext, url: String): BrowserResult {
    require(url.toByteArray().size <= 4096 && url.none { it.isWhitespace() || it.isISOControl() || it == '\\' })
    val uri = Uri.parse(url).normalizeScheme()
    val scheme = uri.scheme
    require(scheme == "http" || scheme == "https")
    // Check the authority without applying URI's escaping rules to the path, query or fragment.
    val server = requireNotNull(uri.encodedAuthority).substringAfterLast('@')
    if (server.startsWith('[')) {
        val address = URI.create("$scheme://$server")
        require(address.host != null && address.port <= 65535)
    } else {
        val host = IDN.toASCII(server.substringBefore(':'))
        require(host.isNotEmpty() && host.all { it.isLetterOrDigit() || it in ".-_" })
        val port = server.substringAfter(':', "")
        require(port.isEmpty() || port.all { it in '0'..'9' } && port.toInt() <= 65535)
    }

    val manager = checkNotNull(context.androidContext).packageManager
    val service = Intent("android.support.customtabs.action.CustomTabsService")
    val providers = manager.queryIntentServices(service, 0).map { it.serviceInfo.packageName }
    // An authority would let a verified app link take precedence over the default browser.
    val browser = Intent(Intent.ACTION_VIEW, Uri.parse("$scheme://")).addCategory(Intent.CATEGORY_BROWSABLE)
    val flags = PackageManager.MATCH_DEFAULT_ONLY
    val preferred = manager.resolveActivity(browser, flags)?.activityInfo?.packageName
    val provider = preferred?.takeIf { it in providers }
        ?: manager.queryIntentActivities(browser, flags or PackageManager.MATCH_ALL)
            .firstOrNull { it.activityInfo.packageName in providers }
            ?.activityInfo?.packageName
        ?: error("No Custom Tabs provider")

    // CustomTabsIntent.EXTRA_SESSION must be present even without a warmed session.
    val tab = Intent(Intent.ACTION_VIEW, uri).apply {
        setPackage(provider)
        putExtras(Bundle().apply { putBinder("android.support.customtabs.extra.SESSION", null) })
    }
    context.present(tab)
    return BrowserResult(dismissed = true)
}
