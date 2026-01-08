/**
 * AutoSizer Component
 * 
 * A simple component that automatically measures its parent container
 * and provides the dimensions to its children. Used with react-window
 * for virtualized lists.
 */

import { useRef, useState, useEffect, useCallback, type ReactNode } from 'react';

interface AutoSizerProps {
  children: (size: { width: number; height: number }) => ReactNode;
  className?: string;
}

export default function AutoSizer({ children, className = '' }: AutoSizerProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });

  const updateSize = useCallback(() => {
    if (containerRef.current) {
      const { width, height } = containerRef.current.getBoundingClientRect();
      setSize((prev) => {
        if (prev.width !== width || prev.height !== height) {
          return { width, height };
        }
        return prev;
      });
    }
  }, []);

  useEffect(() => {
    updateSize();

    // Use ResizeObserver for responsive updates
    const resizeObserver = new ResizeObserver(() => {
      updateSize();
    });

    if (containerRef.current) {
      resizeObserver.observe(containerRef.current);
    }

    return () => {
      resizeObserver.disconnect();
    };
  }, [updateSize]);

  return (
    <div ref={containerRef} className={`w-full h-full ${className}`}>
      {size.width > 0 && size.height > 0 && children(size)}
    </div>
  );
}
