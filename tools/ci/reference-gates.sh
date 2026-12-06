#!/usr/bin/env bash
# Reference-reader gates: ignored tests that compare our saved PDFs against
# pinned Poppler and qpdf builds (see tools/reference/).
#
#   reference-gates.sh skip-args   print `--skip NAME` for every desktop gate,
#                                  for test runs without the reference tools
#   reference-gates.sh run         run every gate; needs REFERENCE_POPPLER_BIN
#                                  (directory) and REFERENCE_QPDF (executable)
set -euo pipefail

# Desktop (pdf-editor-offline-native) gates that drive a real worker child and
# check the saved copy with the reference readers.
native_gates=(
  production_native_worker_multiline_undo_save_and_independent_reference
  production_native_merge_and_saved_copy_pass_independent_text_pixels_geometry_checks
  production_native_overlay_worker_save_and_independent_pixels
  production_native_notes_preserve_page_content_pixels_metadata_and_verified_new_copy
  production_native_child_matches_independent_decrypt_geometry_and_text_without_password_arguments
  production_native_split_saved_chunks_pass_independent_text_pixels_geometry_checks
  production_native_vector_worker_and_independent_saved_pixels
  production_native_visual_signature_worker_and_independent_saved_pixels
  production_native_numbering_child_undo_redo_and_save
  production_native_image_worker_save_history_and_independent_pixels
  production_native_self_host_image_removal_saved_copy_matches_independent_controls
  production_typed_and_image_visual_signatures_preserve_saved_artwork
  production_native_self_host_redaction_copy_and_verified_save
  production_native_font_face_transaction_is_durable_and_source_bound
  production_native_chosen_font_unicode_kerning_and_saved_output
  content_edit_production_native_child_independent_reader_pixels
  production_native_image_replacement_child_and_independent_readers
  production_native_proportional_width_change_is_durable_and_source_bound
  production_native_property_transaction_is_durable_and_source_bound
)

# Library and CLI gates as "package test-target".
target_gates=(
  "pdf-editor-offline-cli native_pages_reference"
  "pdf-editor-offline-cli notes"
  "pdf-render annotations"
  "pdf-editor-offline-cli metadata"
  "pdf-editor-offline-cli note_updates"
  "pdf-convert images"
  "pdf-editor-offline-cli images"
  "pdf-core merge"
  "pdf-core forms"
  "pdf-editor-offline-cli forms"
  "pdf-core text_forms"
  "pdf-core cff_forms"
  "pdf-editor-offline-cli text_forms"
  "pdf-core choice_forms"
  "pdf-editor-offline-cli choice_forms"
  "pdf-core sanitize"
  "pdf-core multiline_forms"
  "pdf-render attachment_icons"
  "pdf-render text_icons"
  "pdf-core text_overlay"
  "pdf-editor-offline-cli split"
  "pdf-core vector_overlay"
  "pdf-core page_numbering"
  "pdf-convert overlay"
  "pdf-core image_overlay"
  "pdf-core image_instances"
  "pdf-editor-offline-cli image_overlay"
  "pdf-core content_edit"
  "pdf-core redaction"
)

# Targets whose ordinary tests also need the readers: run everything in them.
include_ignored_gates=(
  "pdf-core redaction_state"
  "pdf-core image_redaction"
)

case "${1:-}" in
  skip-args)
    for name in "${native_gates[@]}"; do printf -- '--skip %s ' "$name"; done
    echo
    ;;
  run)
    : "${REFERENCE_POPPLER_BIN:?set REFERENCE_POPPLER_BIN to the pinned Poppler bin directory}"
    : "${REFERENCE_QPDF:?set REFERENCE_QPDF to the pinned qpdf executable}"
    # Test suites grew different variable names for the same two tools.
    export PDF_REFERENCE_BIN_DIR="$REFERENCE_POPPLER_BIN"
    export PDF_FORM_POPPLER_BIN="$REFERENCE_POPPLER_BIN"
    export PDF_SANITIZE_POPPLER_BIN="$REFERENCE_POPPLER_BIN"
    export PDF_REFERENCE_QPDF="$REFERENCE_QPDF" PDF_QPDF_BIN="$REFERENCE_QPDF"
    export PDF_FORM_QPDF="$REFERENCE_QPDF" PDF_SANITIZE_QPDF="$REFERENCE_QPDF" QPDF="$REFERENCE_QPDF"
    export PATH="$REFERENCE_POPPLER_BIN:$PATH"
    for gate in "${target_gates[@]}"; do
      read -r package target <<<"$gate"
      echo "::group::$package --test $target"
      cargo test --locked -p "$package" --test "$target" -- --ignored
      echo "::endgroup::"
    done
    for gate in "${include_ignored_gates[@]}"; do
      read -r package target <<<"$gate"
      echo "::group::$package --test $target (all)"
      cargo test --locked -p "$package" --test "$target" -- --include-ignored
      echo "::endgroup::"
    done
    for name in "${native_gates[@]}"; do
      echo "::group::desktop $name"
      cargo test --locked -p pdf-editor-offline-native "$name" -- --ignored
      echo "::endgroup::"
    done
    ;;
  *)
    sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'
    exit 2
    ;;
esac
