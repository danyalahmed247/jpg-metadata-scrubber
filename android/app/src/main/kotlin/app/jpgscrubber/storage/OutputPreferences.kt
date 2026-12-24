package app.jpgscrubber.storage

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import app.jpgscrubber.model.OutputMode
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

private val Context.outputDataStore: DataStore<Preferences> by preferencesDataStore(
    name = "scrubber_preferences"
)

/**
 * Snapshot of persisted user preferences for output handling and verification.
 */
data class UserPreferences(
    val verifyPixelsEnabled: Boolean = true,
    val outputMode: OutputMode = OutputMode.MEDIA_STORE_GALLERY,
    val customSafTreeUri: String? = null,
    val defaultGalleryRelativePath: String = OutputPreferences.DEFAULT_GALLERY_RELATIVE_PATH,
)

/**
 * Centralized DataStore repository for user output & verification settings.
 * Keeping [DEFAULT_GALLERY_RELATIVE_PATH] here allows future rebranding
 * without touching storage writer implementations.
 */
class OutputPreferences(private val context: Context) {

    companion object {
        const val DEFAULT_GALLERY_RELATIVE_PATH = "Pictures/JPGScrubber"

        private val KEY_VERIFY_PIXELS = booleanPreferencesKey("verify_pixels_enabled")
        private val KEY_OUTPUT_MODE = stringPreferencesKey("output_mode")
        private val KEY_CUSTOM_SAF_TREE_URI = stringPreferencesKey("custom_saf_tree_uri")
    }

    val preferences: Flow<UserPreferences> = context.outputDataStore.data.map { prefs ->
        val modeName = prefs[KEY_OUTPUT_MODE]
        val mode = modeName?.let {
            runCatching { OutputMode.valueOf(it) }.getOrNull()
        } ?: OutputMode.MEDIA_STORE_GALLERY

        val safUri = prefs[KEY_CUSTOM_SAF_TREE_URI]
        val effectiveMode = if (mode == OutputMode.CUSTOM_SAF_FOLDER && safUri.isNullOrBlank()) {
            OutputMode.MEDIA_STORE_GALLERY
        } else {
            mode
        }

        UserPreferences(
            verifyPixelsEnabled = prefs[KEY_VERIFY_PIXELS] ?: true,
            outputMode = effectiveMode,
            customSafTreeUri = safUri,
            defaultGalleryRelativePath = DEFAULT_GALLERY_RELATIVE_PATH,
        )
    }

    suspend fun setVerifyPixelsEnabled(enabled: Boolean) {
        context.outputDataStore.edit { prefs ->
            prefs[KEY_VERIFY_PIXELS] = enabled
        }
    }

    suspend fun setCustomSafFolder(treeUri: String) {
        context.outputDataStore.edit { prefs ->
            prefs[KEY_CUSTOM_SAF_TREE_URI] = treeUri
            prefs[KEY_OUTPUT_MODE] = OutputMode.CUSTOM_SAF_FOLDER.name
        }
    }

    suspend fun resetToGalleryAlbum() {
        context.outputDataStore.edit { prefs ->
            prefs.remove(KEY_CUSTOM_SAF_TREE_URI)
            prefs[KEY_OUTPUT_MODE] = OutputMode.MEDIA_STORE_GALLERY.name
        }
    }
}

