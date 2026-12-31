package android.app

import android.graphics.Rect
import android.util.Rational

class PictureInPictureParams(val aspect: Rational?, val source: Rect?, val actions: List<RemoteAction>) {
    class Builder {
        private var aspect: Rational? = null
        private var source: Rect? = null
        fun setAspectRatio(value: Rational?) = apply { aspect = value }
        fun setSourceRectHint(value: Rect?) = apply { source = value }
        private var actions = emptyList<RemoteAction>()
        fun setActions(value: List<RemoteAction>) = apply { actions = value }
        fun build() = PictureInPictureParams(aspect, source, actions)
    }
}

class RemoteAction(icon: android.graphics.drawable.Icon, val title: String, description: String, val press: PendingIntent)
