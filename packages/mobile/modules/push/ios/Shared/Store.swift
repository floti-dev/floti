import Foundation

/** Where bytes are kept. */
protocol Store {
  func read() throws -> Data?
  func write(_ data: Data) throws
  func delete()
}
