package app.jpgscrubber

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text

/**
 * Placeholder launcher activity for Milestone 4 scaffold verification.
 * Replaced with full Material 3 batch queue UI in Milestone 5 (T10).
 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme {
                Surface {
                    Text(text = "JPG Scrubber v${BuildConfig.VERSION_NAME}")
                }
            }
        }
    }
}

