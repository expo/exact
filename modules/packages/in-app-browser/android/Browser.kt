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
    val address = URI.create(url)
    val scheme = address.scheme?.lowercase()
    require(scheme == "http" || scheme == "https")
    // URI leaves international host names unparsed. Check their ASCII spelling and port together.
    val server = if (address.host != null) address else {
        val authority = requireNotNull(address.rawAuthority).substringAfterLast('@')
        val host = authority.substringBefore(':')
        val ascii = IDN.toASCII(host, IDN.USE_STD3_ASCII_RULES)
        URI.create("$scheme://$ascii${authority.removePrefix(host)}")
    }
    require(!server.host.isNullOrEmpty() && server.port <= 65535)

    val manager = checkNotNull(context.androidContext).packageManager
    val service = Intent("android.support.customtabs.action.CustomTabsService")
    val providers = manager.queryIntentServices(service, 0).map { it.serviceInfo.packageName }
    // An authority would let a verified app link take precedence over the default browser.
    val browser = Intent(Intent.ACTION_VIEW, Uri.parse("$scheme://")).addCategory(Intent.CATEGORY_BROWSABLE)
    val flags = PackageManager.MATCH_DEFAULT_ONLY
    val preferred = manager.resolveActivity(browser, flags)?.activityInfo?.packageName
    val provider = preferred?.takeIf { it in providers }
        ?: manager.queryIntentActivities(browser, flags).firstOrNull { it.activityInfo.packageName in providers }
            ?.activityInfo?.packageName
        ?: error("No Custom Tabs provider")

    // CustomTabsIntent.EXTRA_SESSION must be present even without a warmed session.
    val tab = Intent(Intent.ACTION_VIEW, Uri.parse(url).normalizeScheme()).apply {
        setPackage(provider)
        putExtras(Bundle().apply { putBinder("android.support.customtabs.extra.SESSION", null) })
    }
    context.present(tab)
    return BrowserResult(dismissed = true)
}
