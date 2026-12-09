import type { ComponentProps } from 'react';
import { Input } from '@/components/ui/input';

export default function AccountField({
    label,
    error,
    ...input
}: ComponentProps<typeof Input> & {
    label: string;
    error?: string;
}) {
    return (
        <label className="grid gap-2 text-sm">
            {label}
            <Input {...input} aria-invalid={!!error} />
            {error && (
                <span className="text-destructive" role="alert">
                    {error}
                </span>
            )}
        </label>
    );
}
