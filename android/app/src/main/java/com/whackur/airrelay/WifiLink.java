package com.whackur.airrelay;

import android.net.*;

/** A Wi-Fi network together with this phone's private address on it. */
final class WifiLink {
    final Network network;
    final LinkAddress link;

    private WifiLink(Network network, LinkAddress link) { this.network = network; this.link = link; }

    /** LinkAddress.equals also compares flags and lease times, which change while the connection works. */
    boolean matches(WifiLink other) {
        return other != null && network.equals(other.network)
                && link.getAddress().equals(other.link.getAddress())
                && link.getPrefixLength() == other.link.getPrefixLength();
    }

    @SuppressWarnings("deprecation")
    static WifiLink find(ConnectivityManager cm) {
        for (Network network : cm.getAllNetworks()) {
            NetworkCapabilities caps = cm.getNetworkCapabilities(network);
            if (caps == null || !caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
                    || !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)) continue;
            LinkProperties links = cm.getLinkProperties(network);
            if (links != null) for (LinkAddress link : links.getLinkAddresses())
                if (Wire.privateIp(link.getAddress())) return new WifiLink(network, link);
        }
        return null;
    }
}
