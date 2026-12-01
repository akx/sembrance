// Package server implements a tiny HTTP server. It is used for testing.
//
// The server listens on a port, which is chosen by the caller, and serves files
// from a directory.
//
//	srv := server.New(":8080") // Code. Untouched.
//	srv.Run()
//
// Features:
//   - Static files. Served as-is.
//   - Directory listings, which are generated on the fly for every request.
package server

//go:generate stringer -type=Mode

// Mode is a server mode. It controls logging.
type Mode int
