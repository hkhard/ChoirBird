// PERF-04: Apple Music on the Mac, for a score that follows a song.
//
// Apple Music is protected: no sound reaches the app. MusicKit's
// ApplicationMusicPlayer (macOS 14 and later) plays the song beside our
// mixer, and the Rust side (`apple_music::Follower`) keeps the two in step.
// This file only passes calls on. Every function is called from a
// background thread, never from the main thread: the ones that wait
// (authorize, search, load) block the caller until MusicKit has answered.
//
// The app makes no network call of its own; MusicKit, a system framework,
// searches the catalogue and streams the song with the singer's
// subscription.

import Foundation
import MusicKit

/// Run async work on the main actor and wait for it (background callers only).
private func wait<T>(_ fallback: T, _ work: @escaping @MainActor () async -> T) -> T {
    if Thread.isMainThread {
        return fallback
    }
    let done = DispatchSemaphore(value: 0)
    var out = fallback
    Task { @MainActor in
        out = await work()
        done.signal()
    }
    done.wait()
    return out
}

private func onMain(_ work: @escaping @MainActor () -> Void) {
    DispatchQueue.main.async { MainActor.assumeIsolated(work) }
}

private func text(_ s: String) -> UnsafeMutablePointer<CChar>? {
    strdup(s)
}

private func json(_ value: Any) -> UnsafeMutablePointer<CChar>? {
    guard let data = try? JSONSerialization.data(withJSONObject: value),
          let s = String(data: data, encoding: .utf8) else {
        return text("{\"err\":\"json\"}")
    }
    return text(s)
}

/// The player exists on this macOS.
@_cdecl("cb_music_available")
public func cbMusicAvailable() -> Bool {
    if #available(macOS 14.0, *) {
        return true
    }
    return false
}

/// Ask the user for access to Apple Music. 1: allowed.
@_cdecl("cb_music_authorize")
public func cbMusicAuthorize() -> Int32 {
    wait(0) {
        if MusicAuthorization.currentStatus == .authorized {
            return 1
        }
        return await MusicAuthorization.request() == .authorized ? 1 : 0
    }
}

/// Songs of the catalogue that match `term`, as JSON:
/// `{"ok":[{"store_id","title","artist","album","duration_sec"}]}` or
/// `{"err":"..."}`. Free the answer with `cb_music_free`.
@_cdecl("cb_music_search")
public func cbMusicSearch(_ term: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>? {
    let term = String(cString: term)
    let answer: [String: Any] = wait(["err": "main-thread"]) {
        do {
            var request = MusicCatalogSearchRequest(term: term, types: [Song.self])
            request.limit = 25
            let response = try await request.response()
            let songs: [[String: Any]] = response.songs.map { song in
                [
                    "store_id": song.id.rawValue,
                    "title": song.title,
                    "artist": song.artistName,
                    "album": song.albumTitle ?? "",
                    "duration_sec": song.duration ?? 0,
                ]
            }
            return ["ok": songs]
        } catch {
            return ["err": "\(error)"]
        }
    }
    return json(answer)
}

@_cdecl("cb_music_free")
public func cbMusicFree(_ p: UnsafeMutablePointer<CChar>?) {
    free(p)
}

/// Put the song with this catalogue id in the player and get it ready.
/// 1: ready. 0: not (no network, no subscription, not on this macOS).
@_cdecl("cb_music_load")
public func cbMusicLoad(_ id: UnsafePointer<CChar>) -> Int32 {
    let id = String(cString: id)
    guard #available(macOS 14.0, *) else {
        return 0
    }
    return wait(0) {
        do {
            let request = MusicCatalogResourceRequest<Song>(matching: \.id, equalTo: MusicItemID(id))
            guard let song = try await request.response().items.first else {
                return 0
            }
            let player = ApplicationMusicPlayer.shared
            player.queue = [song]
            try await player.prepareToPlay()
            return 1
        } catch {
            return 0
        }
    }
}

/// What the player is doing now.
@_cdecl("cb_music_state")
public func cbMusicState(
    _ playing: UnsafeMutablePointer<Bool>,
    _ time: UnsafeMutablePointer<Double>,
    _ rate: UnsafeMutablePointer<Double>
) {
    playing.pointee = false
    time.pointee = 0
    rate.pointee = 1
    guard #available(macOS 14.0, *), !Thread.isMainThread else {
        return
    }
    DispatchQueue.main.sync {
        MainActor.assumeIsolated {
            let player = ApplicationMusicPlayer.shared
            playing.pointee = player.state.playbackStatus == .playing
            time.pointee = player.playbackTime
            rate.pointee = Double(player.state.playbackRate)
        }
    }
}

/// Start the song at this second.
@_cdecl("cb_music_play_at")
public func cbMusicPlayAt(_ second: Double) {
    guard #available(macOS 14.0, *) else {
        return
    }
    onMain {
        let player = ApplicationMusicPlayer.shared
        player.playbackTime = second
        Task { @MainActor in
            try? await player.play()
        }
    }
}

@_cdecl("cb_music_pause")
public func cbMusicPause() {
    guard #available(macOS 14.0, *) else {
        return
    }
    onMain {
        ApplicationMusicPlayer.shared.pause()
    }
}

@_cdecl("cb_music_seek")
public func cbMusicSeek(_ second: Double) {
    guard #available(macOS 14.0, *) else {
        return
    }
    onMain {
        ApplicationMusicPlayer.shared.playbackTime = second
    }
}

@_cdecl("cb_music_rate")
public func cbMusicRate(_ rate: Double) {
    guard #available(macOS 14.0, *) else {
        return
    }
    onMain {
        ApplicationMusicPlayer.shared.state.playbackRate = Float(rate)
    }
}
