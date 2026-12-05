package ru.moscow.lineaccess

import android.os.Bundle
import androidx.activity.compose.BackHandler
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.runtime.getValue
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dagger.hilt.android.AndroidEntryPoint
import ru.moscow.lineaccess.ui.CatalogScreen
import ru.moscow.lineaccess.ui.CatalogViewModel
import ru.moscow.lineaccess.ui.LineAccessTheme
import ru.moscow.lineaccess.ui.PointDetailScreen
import ru.moscow.lineaccess.ui.PointDetailViewModel

@AndroidEntryPoint
class MainActivity : ComponentActivity() {
    private val viewModel: CatalogViewModel by viewModels()
    private val detailViewModel: PointDetailViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            LineAccessTheme {
                WithServerAccess {
                    val state by viewModel.state.collectAsStateWithLifecycle()
                    var selectedPoint by rememberSaveable { mutableStateOf<Long?>(null) }
                    val id = selectedPoint
                    if (id == null) {
                        CatalogScreen(
                            state,
                            isMock = BuildConfig.FLAVOR == "dev",
                            onOpenPoint = { selectedPoint = it },
                            onRefresh = viewModel::refresh
                        )
                    } else {
                        LaunchedEffect(id) { detailViewModel.open(id) }
                        val detail by detailViewModel.state.collectAsStateWithLifecycle()
                        val back = {
                            detailViewModel.close()
                            selectedPoint = null
                        }
                        BackHandler(onBack = back)
                        PointDetailScreen(
                            state = detail,
                            onBack = back,
                            onRetry = detailViewModel::retry,
                            loadMap = detailViewModel::loadMap
                        )
                    }
                }
            }
        }
    }
}
