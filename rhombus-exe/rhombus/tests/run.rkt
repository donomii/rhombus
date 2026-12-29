#lang racket/base
(require racket/port
         racket/runtime-path
         racket/system)

(define-runtime-path runner "../run.rhm")

(define (check-repl . args)
  (define out (open-output-string))
  (define err (open-output-string))
  (define ok?
    (parameterize ([current-input-port (open-input-string "1 + 2\n")]
                   [current-output-port out]
                   [current-error-port err])
      (apply system* (find-system-path 'exec-file) runner "-u" args)))
  (unless (and ok?
               (equal? (get-output-string err) "")
               (regexp-match? #rx"> 3\r?\n" (get-output-string out)))
    (error 'check-repl "failed for ~s; stdout: ~s; stderr: ~s"
           args (get-output-string out) (get-output-string err))))

;; A preceding REPL flag requires initialization of the default language.
(check-repl "-i" "-l" "rhombus/date")
(check-repl "--repl" "--lib" "rhombus/date")

;; Loading a library first, or explicitly using -n, still skips the init library.
(check-repl "-I" "rhombus-test-missing-init" "-l" "rhombus" "-i")
(check-repl "-I" "rhombus-test-missing-init" "-n" "-i" "-l" "rhombus")
