export default function CheckoutGateway({ gateways, error }: { gateways: string[]; error?: string }) {
    if (gateways.length <= 1) {
        return (
            <>
                <input type="hidden" name="gateway" value={gateways[0] ?? ''} />
                {error && (
                    <span role="alert" className="text-sm text-destructive">
                        {error}
                    </span>
                )}
            </>
        );
    }
    return (
        <label className="grid gap-2 text-sm">
            Payment method
            <select name="gateway" className="rounded-md border bg-background px-3 py-2">
                {gateways.map((gateway) => (
                    <option value={gateway} key={gateway}>
                        {gateway === 'paypal' ? 'PayPal' : 'Card with Stripe'}
                    </option>
                ))}
            </select>
            {error && (
                <span role="alert" className="text-destructive">
                    {error}
                </span>
            )}
        </label>
    );
}
