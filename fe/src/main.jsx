import { render } from 'preact'
import App from './app.jsx'
import WalletProvider from './wallet.jsx'
import './style.css'

render(<WalletProvider><App /></WalletProvider>, document.getElementById('app'))
