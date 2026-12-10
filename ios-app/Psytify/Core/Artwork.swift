import SwiftUI
import UIKit

/// Decoded covers, by address and side. The core fetches and decodes them (`PsytifyCore.artwork`); the app
/// turns the RGBA pixels into an image and keeps a few.
@MainActor
final class ArtworkCache {
    static let shared = ArtworkCache()

    private let cache = NSCache<NSString, UIImage>()

    private init() {
        cache.countLimit = 200
    }

    func image(url: String, side: UInt32?, core: PsytifyCore) async -> UIImage? {
        let key = "\(side ?? 0)|\(url)" as NSString
        if let hit = cache.object(forKey: key) {
            return hit
        }
        let cover: Cover?
        if let side {
            cover = await core.artworkSide(url: url, side: side)
        } else {
            cover = await core.artwork(url: url)
        }
        guard let cover, let image = Self.uiImage(cover) else { return nil }
        cache.setObject(image, forKey: key)
        return image
    }

    /// The cover's square of RGBA bytes as an image. The alpha byte is kept (premultiplied), so a cover with transparency does not turn opaque.
    private static func uiImage(_ cover: Cover) -> UIImage? {
        let side = Int(cover.side)
        guard side > 0, cover.rgba.count >= side * side * 4 else { return nil }
        guard let provider = CGDataProvider(data: cover.rgba as CFData) else { return nil }
        let info = CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue)
        guard let image = CGImage(
            width: side,
            height: side,
            bitsPerComponent: 8,
            bitsPerPixel: 32,
            bytesPerRow: side * 4,
            space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: info,
            provider: provider,
            decode: nil,
            shouldInterpolate: true,
            intent: .defaultIntent
        ) else { return nil }
        return UIImage(cgImage: image)
    }
}

/// A cover as a square with soft corners; the picture fills it, a note stands in until it arrives.
struct CoverImage: View {
    @EnvironmentObject private var store: CoreStore
    let url: String?
    var side: UInt32?
    var radius: CGFloat = PsytifyShape.soft
    var round = false
    @State private var image: UIImage?

    var body: some View {
        Color.clear
            .aspectRatio(1, contentMode: .fit)
            .overlay {
                ZStack {
                    PsytifyScheme.surfaceContainerHighest
                    if let image {
                        Image(uiImage: image)
                            .resizable()
                            .scaledToFill()
                    } else {
                        Image(systemName: "music.note")
                            .foregroundStyle(PsytifyPalette.textSecondary)
                    }
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: round ? PsytifyShape.pill : radius, style: .continuous))
            .accessibilityHidden(true)
            .task(id: url) {
                guard let url, let core = store.core else {
                    image = nil
                    return
                }
                image = await ArtworkCache.shared.image(url: url, side: side, core: core)
            }
    }
}
