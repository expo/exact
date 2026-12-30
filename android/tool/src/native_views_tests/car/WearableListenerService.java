package com.google.android.gms.wearable;

import android.app.Service;
import android.content.Intent;
import android.os.Binder;
import android.os.IBinder;
import android.os.Parcel;

public abstract class WearableListenerService extends Service {
    public int deliveries;

    public final IBinder onBind(Intent intent) {
        return new Binder() {
            @Override
            protected boolean onTransact(int code, Parcel data, Parcel reply, int flags) {
                deliveries++;
                return true;
            }
        };
    }

    public boolean onUnbind(Intent intent) { return false; }
}
